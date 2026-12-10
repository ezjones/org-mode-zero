# emacsnext Plan 3 — Navigation shell (search, minibuffer, menus, settings, themes, key presets) — Implementation Plan

Architect ruling: docs/superpowers/reviews/plan3-navigation-shell/architect-1.md (B1–B7, splits and minors 1–12 applied).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Get around the app the way the user does in Emacs (`M-x`, `M-r`, `C-\`, `C-c s`, `C-x b`) and make it feel
like a full desktop app: one command registry with Emacs / Windows / macOS key presets that switch live, ten doom
themes with doom's Org faces, a settings page, and a File/Edit/View/Go/Help menu bar in the title bar. Part B adds
the Telescope search overlay, the `en-search` core and the minibuffer (vertico/orderless/marginalia/consult/embark).
Still read-only: nothing writes a user file.

**Architecture:** `en-ext` (no GPUI) holds the command registry: each command's id, M-x name, description, menu
place and enabled rule, and the three presets' binding tables, plus pure checks and key-label formatting. Every
surface reads it: the binder, the menus, the settings page's key table, part B's M-x. All presets are bound at
start-up, each row under a key-context tag (`preset_emacs > OrgEditor`); the Workspace draws one outer node whose
key context is the active preset's tag, so switching presets is a re-render, not a keymap rebuild. Themes are data
(`en-app/src/doom.rs`): doom's palette, the semantic colours doom derives from it, and the Org faces per theme,
mapped onto the app's `Palette` and en-editor's `EditorTheme`.

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0` (GPUI from `gpui-pre =0.3.11`, components from
`gpui-component 0.9.0`), plan 1 and plan 2 crates. Part B adds `nucleo-matcher =0.3.1` (MPL-2.0, in `en-search` only; its licence ships in `crates/en-app/licenses/`).

**Spec:** `docs/superpowers/specs/2026-11-18-emacsnext-navigation-shell-design.md` (approved 2026-11-18), extending
`docs/superpowers/specs/2026-11-17-emacsnext-design.md` ("Decided by the user"). Plan 2 (with amendment 1 and
follow-up Tasks 14-19, issues #38-#43) is merged to main before this plan starts.

## Global Constraints

Plan 2's Global Constraints stay binding where they still apply. Restated and added:

- **Read-only for user files.** No edit, no save. The only writers are `crates/en-app/src/app_data.rs` (settings,
  fold memory; part B adds minibuffer history) and `crates/org-index/src/cache.rs`, both into the app data folder,
  atomically. Never write into `~/org` or the Windows Documents\org folder; tests use tempdirs and `org-fixtures`,
  each writing test line marked `// gate: allowed`.
- `org-core` is not changed. `org-core`, `org-index`, `org-view`, `en-ext` and part B's `en-search` have no GPUI.
- `gpui-kit = "=0.9.0"`; GPUI imported as `use gpui_kit::*;`; components from `gpui_kit::component::…`. Windows open
  through `gpui_kit::open_window` (so `Root` is present). Use `component::Theme::update`, not `global_mut`.
- **One registry.** Command ids, M-x names, descriptions, menu places and every key string live in
  `crates/en-ext/src/lib.rs` only. Binders, menus, the settings key table and the minibuffer read it; no other file
  spells a key string, except gpui-component's own bindings and tests.
- **Key contexts** (exact strings): `Workspace`, `OrgEditor`, `SidebarFilter > Input` (the sidebar filter box;
  Task 1 wraps it in a `SidebarFilter` node), `Minibuffer > Input` and `SearchOverlay > Input` (part B: the prompt is
  a gpui-component `Input`, which binds `up down pageup pagedown tab escape ctrl-v` in its own context, so rows
  that must beat it name `… > Input` and are bound after `gpui_kit::init`). Each row is bound once per preset with the predicate
  `"<tag> > <context>"`, tags `preset_emacs`, `preset_windows`, `preset_macos`. The keymap is never cleared
  (`cx.clear_key_bindings` would also drop gpui-component's Input, Root and menu bindings).
- **Commands from anywhere** run through `Workspace::run_command` (Shared interfaces), never by calling a handler
  directly, so a menu, M-x and a key do the same thing.
- **Themes:** colour values are copied from doom-themes (MIT, commit `a59202912ad5`, 2026-08-26), with its licence
  text shipped in `crates/en-app/licenses/doom-themes-MIT.txt`. No elisp is copied; the tables below are the source.
- **Porting from ezwrite** as in plan 2 (gpui-kit 0.6.6 → 0.9.0; ezwrite itself is not changed).
- `RUSTFLAGS=-D warnings`; every crate `publish = false`; no LICENSE file for the project. Public types derive
  `Debug, Clone, PartialEq, Eq` where their fields allow (`Copy` for small enums).
- Headless tests use `#[gpui_kit::test]` and GPUI's test text system; they assert on state, rows and text, never on
  font metrics. Linux runs set `WAYLAND_DISPLAY=` (the gate exports it).
- Every task: test first (Expected: FAIL), implement, `tools/gate.sh` (Expected: `gate: passed`), commit. The plan's
  last task (part B's last) runs `tools/gate.sh --full`.
- **Part B:** `en-search` depends on `nucleo-matcher =0.3.1`, `serde`, `serde_json` only; it reads Org files (read-only)
  and never writes. Search and filter work over more than `SYNC_MAX` candidates, and every text query, runs on
  `background_spawn`; each answer carries a generation and a stale one is dropped. The minibuffer history is
  `minibuffer-history.json`, written only through `AppData::write`. Part B's new key rows (`mb::backspace`, the Emacs
  `ctrl-x` `NoAction` rows) live in `en-ext` like every other row. Budgets (release, `#[ignore]`, run by `gate.sh --full`):
  a 2-word text query over 1,500 files / 20 MB < 50 ms; orderless over 100,000 candidates < 50 ms.

## Review Focus

1. **Live preset switch.** Switching Emacs → Windows → Emacs leaves no stale row and keeps every binding that is
   not ours: after the switch to Windows `ctrl-n` no longer moves the caret, Tab still cycles, Backspace still edits
   the sidebar filter; back in Emacs `ctrl-n` moves again. → Task 2 `preset_switch_rebinds_live`.
2. **No hidden keys.** In no preset does an `OrgEditor` row hide a `Workspace` row with the same keys, and no full
   binding is the prefix of another on the same dispatch path (that would make GPUI wait on every press).
   → Task 1 `no_shadowing_in_any_preset`, `no_prefix_clash_in_any_preset`. This covers our own rows only (architect
   minor 4): gpui-component's `Input` also binds `ctrl-h` (Replace), `ctrl-f` (Search), `ctrl-a` (SelectAll on
   Linux/Windows) and `ctrl-.` in context `Input`. `C-h k` / `C-h x` typed in a text box still work (the longer
   Workspace row stays pending), but a lone `C-h` waits 1 s there, and Emacs `C-a` / `C-f` in a prompt select all or do
   nothing. That is accepted.
3. **Theme fidelity.** Each theme's colours equal the tables; derived colours follow the stated formula; level 9
   takes level 1's colour (Org cycles level faces). → Task 3 `derived_colours_follow_formula`,
   `heading_colours_cycle_after_eight`.
4. **Settings stay loadable and saveable.** An old `settings.json` with `"scheme": "dark"` migrates; an unknown
   theme or preset id falls back to the default and the file still saves; unknown keys survive.
   → Task 4 `old_scheme_migrates`, `unknown_ids_fall_back_and_save` (and Task 2 `unknown_preset_falls_back`).
5. **Commands reach their target.** An editor command run from a menu or `run_command` acts on the active editor
   even when focus is in the filter box; disabled Edit items do nothing. → Task 2 `run_command_reaches_editor`,
   Task 7b `disabled_edit_items_do_nothing`.
6. **Stale answers never land.** An older query's result (overlay or minibuffer) is dropped. → Task 11a
   `stale_results_dropped`, Task 12a `stale_apply_ignored`.
7. **Offsets land on the match.** A text hit opens with the point on the matched word, also with a BOM, CRLF and folded
   text (the corpus reads bytes exactly as `read_document`). → Task 8a `crlf_and_bom_offsets`, Task 11b `bom_crlf_offsets_land`.
8. **Preview restores exactly.** `C-g` after previewing puts back the theme, the point, the folds and the marks;
   accept never runs restore. → Task 12c-1 `preview_after_rest_and_restore_once`, Task 13a `load_theme_previews_and_restores`,
   Task 13c `consult_line_previews_and_restores`.
9. **Budgets and the UI thread.** → Task 8b `text_query_budget_20mb`, Task 9 `budget_100k_candidates`, Task 12b-1
   `big_candidate_set_off_thread`.
10. **Still read-only; Input's own keys survive.** find-file of a missing path creates nothing; embark copies to the
    clipboard only; Backspace still deletes in the prompt and `ctrl-x b` works inside a minibuffer. → Task 13b
    `missing_file_is_a_message`, Task 12b-2 `backspace_falls_through`, `ctrl_x_prefix_inside_minibuffer`.

---

## Shared interfaces (parts A and B)

Part A builds everything in this section except what is marked *part B*. Part B's tasks are numbered from
**Task 8** on; part A uses Tasks 1-7.

### Command registry (`en-ext`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preset { #[default] Emacs, Windows, MacOs }
impl Preset {
    pub const ALL: [Preset; 3];                     // [Emacs, Windows, MacOs]
    pub fn id(self) -> &'static str;                // "emacs" | "windows" | "macos"   (settings value)
    pub fn label(self) -> &'static str;             // "Emacs" | "Windows" | "macOS"
    pub fn tag(self) -> &'static str;               // "preset_emacs" | "preset_windows" | "preset_macos"
    pub fn from_id(s: &str) -> Option<Preset>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Menu { File, Edit, View, Go, Help }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum When { Always, HasTab, CanGoBack, CanGoForward, Never }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Check { None, Sidebar, Properties, Markup, Zen }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuPlace { pub menu: Menu, pub order: u16, pub label: &'static str, pub separator_before: bool, pub check: Check }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub id: &'static str,            // "editor::narrow_subtree" — also the GPUI action name
    pub name: &'static str,          // "narrow-to-subtree" — the M-x name, unique
    pub description: &'static str,   // one line, for marginalia and the settings key table
    pub in_mx: bool,                 // listed by M-x
    pub menu: Option<MenuPlace>,
    pub enabled: When,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding { pub keys: &'static str, pub command: &'static str, pub context: &'static str }

pub fn commands() -> &'static [Command];
pub fn command(id: &str) -> Option<&'static Command>;
pub fn command_by_name(name: &str) -> Option<&'static Command>;
pub fn bindings(p: Preset) -> Vec<Binding>;          // the preset's whole table, in the order below
pub fn default_bindings() -> Vec<Binding>;           // = bindings(Preset::Emacs); kept for existing callers
pub fn conflicts(b: &[Binding]) -> Vec<(&'static str, &'static str)>;               // unchanged (same keys, same context)
pub fn shadowed(b: &[Binding]) -> Vec<(&'static str, &'static str, &'static str)>;  // (keys, OrgEditor cmd, Workspace cmd)
pub fn prefix_clashes(b: &[Binding]) -> Vec<(&'static str, &'static str)>;         // (shorter keys, longer keys)
pub fn check_keys(keys: &str) -> Result<(), String>;
pub fn format_keys(p: Preset, keys: &str) -> String;
pub fn key_label(p: Preset, id: &str) -> Option<String>;   // format_keys of the command's first row in bindings(p)
pub fn meta_command(p: Preset, key: &str) -> Option<&'static str>; // Escape-as-Meta: Emacs only
pub fn menu_items(m: Menu) -> Vec<&'static Command>;  // commands with that menu, by order
```

- `prefix_clashes`: keys `A` and `B` where `B` starts with `A` + `" "`, in contexts on one dispatch path (equal, or
  one of them is `Workspace`). Rows whose keys start with `"escape "` are not in the tables at all (see Escape).
- `shadowed`: the same keys in an `OrgEditor` row and a `Workspace` row with different commands. `Minibuffer > Input` and
  `SearchOverlay > Input` rows are meant to override `Workspace` while they have focus and are not checked.
- `check_keys`: strokes separated by one space; each stroke is modifiers from `ctrl`, `alt`, `shift`, `cmd`, each
  followed by `-`, then a key: one printable ASCII character other than space and `-`, or one of `enter tab escape
  space backspace delete left right up down home end pageup pagedown f1`…`f12`.
- `format_keys` (exact rules; strokes joined by one space):
  - Emacs: modifiers `C-`, `M-`, `S-`, `s-` (ctrl, alt, shift, cmd) in that order; `enter`→`RET`, `tab`→`TAB`,
    `escape`→`ESC`, `space`→`SPC`, `backspace`→`DEL`; other named keys in angle brackets (`<left>`, `<f10>`,
    `<prior>` for pageup, `<next>` for pagedown, `<home>`, `<end>`, `<delete>`); characters as they are.
  - Windows: `Ctrl+`, `Alt+`, `Shift+`, `Win+` in that order; letters upper-case; `Enter Tab Esc Space Backspace
    Delete Left Right Up Down Home End PgUp PgDn F1…F12`; other characters as they are.
  - macOS: `⌃ ⌥ ⇧ ⌘` in that order with no separator, then the key; letters upper-case; `↩ ⇥ ⎋ Space ⌫ ⌦ ← → ↑ ↓
    Home End PgUp PgDn F1…F12`.
- `meta_command(Emacs, k)`: the command of the first `Workspace` or `OrgEditor` row of the Emacs table whose keys
  are exactly `"alt-" + k`; `None` for the other presets.

**Command id → GPUI action.** The id is the action's name: `actions!(app, [#[action(name = "toggle_zen")] ToggleZen,
…])` makes `app::toggle_zen` resolve through `cx.build_action(id, None)`. Namespaces: `editor` (declared in
en-editor), `app`, `search`, `mb` (declared in `en-app/src/commands.rs`, Task 2, including every part-B id, so every
row binds from Task 2 on; part B adds handlers, see Placeholders).

### The tables

`—` means no row in that preset. Several keys in a cell are several rows, in that order (the first is the label).
"(as built)" rows are kept verbatim from main (Task 1 copies them; their ids, keys and contexts are whatever plan 2
Tasks 18-19 merged). Menu column: `Menu/order label` (`+sep` = separator before; `[x]` = check).

A command whose name cell is `—` (zen's Escape row `app::leave_zen`, `app::menu_*`, the Minibuffer-local and
search-overlay rows) gets `in_mx: false` and the name made from its id: `::` and `_` become `-` (`app::leave_zen` →
`app-leave-zen`, `mb::page_down` → `mb-page-down`). The `NoAction` rows (Task 12b-1) use command `"zed::NoAction"`, are
bound with `cx.build_action("zed::NoAction", None)`, and are skipped by `key_label`, `meta_command`, `shadowed` and
`prefix_clashes`.

**Editor (context `OrgEditor`)** — all `in_mx: true` except the motions (`up`…`doc_end`: `false`); `enabled: Always`:

| id | name | Emacs | Windows | macOS |
|---|---|---|---|---|
| `editor::cycle_local` | `org-cycle` | `tab` | `tab` | `tab` |
| `editor::cycle_global` | `org-shifttab` | `shift-tab` | `shift-tab` | `shift-tab` |
| `editor::narrow_subtree` | `narrow-to-subtree` | `ctrl-x n s` | `ctrl-x n s` | `ctrl-x n s` |
| `editor::widen` | `widen` | `ctrl-x n w` | `ctrl-x n w` | `ctrl-x n w` |
| `editor::up` | `previous-line` | `up`, `ctrl-p` | `up` | `up` |
| `editor::down` | `next-line` | `down`, `ctrl-n` | `down` | `down` |
| `editor::left` | `backward-char` | `left`, `ctrl-b` | `left` | `left` |
| `editor::right` | `forward-char` | `right`, `ctrl-f` | `right` | `right` |
| `editor::line_start` | `beginning-of-line` | `home`, `ctrl-a` | `home` | `home`, `cmd-left` |
| `editor::line_end` | `end-of-line` | `end`, `ctrl-e` | `end` | `end`, `cmd-right` |
| `editor::page_up` | `scroll-down-command` | `pageup`, `alt-v` | `pageup` | `pageup` |
| `editor::page_down` | `scroll-up-command` | `pagedown`, `ctrl-v` | `pagedown` | `pagedown` |
| `editor::doc_start` | `beginning-of-buffer` | `ctrl-home`, `alt-<` | `ctrl-home` | `cmd-up` |
| `editor::doc_end` | `end-of-buffer` | `ctrl-end`, `alt->` | `ctrl-end` | `cmd-down` |

Tab / Shift+Tab and the Org keys (`ctrl-x n s/w` today, `ctrl-c ctrl-…` from plan 4) are the same in every preset.

**Workspace (context `Workspace` unless noted)** — `in_mx: true` unless noted:

| id | name | Emacs | Windows | macOS | enabled | menu |
|---|---|---|---|---|---|---|
| `mb::execute_command` *(B)* | `execute-extended-command` | `alt-x` (+ Escape x) | `ctrl-shift-p`, `alt-x` | `cmd-shift-p` | Always | Go/50 `Execute Command` +sep |
| `search::text` *(B)* | `search-text` | `ctrl-\` | `ctrl-shift-f` | `cmd-shift-f` | Always | Edit/60 `Find in Files` +sep |
| `search::headings` *(B)* | `search-headings` | `alt-r` | `ctrl-t` | `cmd-t` | Always | Go/30 `Go to Heading` +sep |
| `search::files` *(B)* | `search-files` | `ctrl-c s` | `ctrl-p` | `cmd-p` | Always | Go/40 `Go to File` |
| `mb::switch_buffer` *(B)* | `switch-to-buffer` | `ctrl-x b` | — | — | Always | Go/45 `Switch Tab` |
| `mb::find_file` *(B)* | `find-file` | `ctrl-x ctrl-f` | — | — | Always | — |
| `mb::open_folder` *(B)* | `open-folder` | `ctrl-x d` | — | — | Always | — |
| `mb::consult_line` *(B)* | `consult-line` | `alt-g l` | `ctrl-f` | `cmd-f` | HasTab | — |
| `mb::consult_outline` *(B)* | `consult-outline` | `alt-g o` | — | — | HasTab | — |
| `mb::load_theme` *(B)* | `load-theme` | — | — | — | Always | — |
| `mb::describe_key` *(B)* | `describe-key` | `ctrl-h k` | — | — | Always | — |
| `mb::describe_command` *(B)* | `describe-command` | `ctrl-h x` | — | — | Always | — |
| `mb::customize_variable` *(B)* | `customize-variable` | — | — | — | Always | — |
| `app::open_file` (Task 19; its `ctrl-x ctrl-f` row is removed) | `open-file-dialog` | `ctrl-o` | `ctrl-o` | `cmd-o` | Always | File/10 `Open File…` |
| `app::open_folder` (as built) | `open-folder-dialog` | `ctrl-shift-o` | `ctrl-shift-o` | `cmd-shift-o` | Always | File/20 `Open Folder…` |
| `app::close_tab` | `close-tab` | `ctrl-w`, `ctrl-x k` | `ctrl-w` | `cmd-w` | HasTab | File/30 `Close Tab` +sep |
| `app::settings` | `settings` | — | `ctrl-,` | `cmd-,` | Always | File/40 `Settings` +sep |
| `app::quit` | `quit` | `ctrl-x ctrl-c` | — | `cmd-q` | Always | File/50 `Quit` +sep |
| `app::undo` | `undo` | — | — | — | Never | Edit/10 `Undo` |
| `app::cut` / `copy` / `paste` | `cut` / `copy` / `paste` | — | — | — | Never | Edit/20 +sep, 30, 40 |
| `app::select_all` | `select-all` | — | — | — | Never | Edit/50 `Select All` |
| `app::toggle_sidebar` | `toggle-sidebar` | `ctrl-c b` | `ctrl-b` | `cmd-b` | Always | View/10 `Sidebar` [x Sidebar] |
| `app::toggle_properties` | `toggle-properties-panel` | `ctrl-c p` | `alt-enter` | `cmd-i` | Always | View/20 `Properties Panel` [x Properties] |
| `app::toggle_markup` | `toggle-show-markup` | `ctrl-c m` | `ctrl-shift-m` | `cmd-shift-m` | Always | View/30 `Show Markup` [x Markup] |
| `app::toggle_zen` (as built, Task 18) | `toggle-zen` | `f11` | `f11` | `ctrl-cmd-f` | Always | View/40 `Zen` [x Zen] |
| zen's Escape row (as built) | — | (as built) | (as built) | (as built) | — | — |
| `app::back` | `go-back` | `alt-left` | `alt-left` | `cmd-[` | CanGoBack | Go/10 `Back` |
| `app::forward` | `go-forward` | `alt-right` | `alt-right` | `cmd-]` | CanGoForward | Go/20 `Forward` |
| `app::next_tab` | `next-tab` | `ctrl-tab` | `ctrl-tab` | `ctrl-tab` | HasTab | — |
| `app::prev_tab` | `previous-tab` | `ctrl-shift-tab` | `ctrl-shift-tab` | `ctrl-shift-tab` | HasTab | — |
| `app::menu_bar_open` | `menu-bar-open` | `f10` | `f10` | `f10` | Always | — |
| `app::menu_file` … `app::menu_help` (`in_mx: false`) | — | — | `alt-f` `alt-e` `alt-v` `alt-g` `alt-h` | — | Always | — |
| `app::describe_bindings` | `describe-bindings` | `ctrl-h b` | — | — | Always | Help/10 `Keyboard Shortcuts` |
| `app::about` | `about` | — | — | — | Always | Help/20 `About` |
| `app::clear_filter` (`in_mx: false`; context `SidebarFilter > Input`) | `clear-filter` | `escape` | `escape` | `escape` | Always | — |

View ▸ `Theme ▸` (View/50, +sep) is a submenu built from the theme list (Task 7b), not a command.
Edit items have no keys until plan 4 adds editing; their labels show no key.

**Minibuffer-local (context `Minibuffer > Input`; actions are part B's, declared in Task 2; `in_mx: false`).** The same
rows in every preset, except that the Emacs motions `ctrl-n`, `ctrl-p`, `ctrl-v`, `alt-v`, `alt-<`, `alt->` are
Emacs-only, so in Windows and macOS `ctrl-v` pastes and `ctrl-x` cuts in the prompt (architect minor 2; `mb::first` and
`mb::last` have no key there): `mb::next` `down`, Emacs also `ctrl-n` · `mb::prev` `up`, Emacs also `ctrl-p` ·
`mb::page_down` `pagedown`, Emacs also `ctrl-v` · `mb::page_up` `pageup`, Emacs also `alt-v` · `mb::first` Emacs
`alt-<` · `mb::last` Emacs `alt->` · `mb::insert` `tab` · `mb::accept`
`enter` · `mb::accept_input` `alt-enter` · `mb::quit` `escape`, `ctrl-g` · `mb::history_prev` `alt-p` ·
`mb::history_next` `alt-n` · `mb::embark_act` `ctrl-.` · `mb::embark_collect` `ctrl-,`.

**Search overlay (context `SearchOverlay > Input`, every preset except as noted, part B's actions, `in_mx: false`):**
`search::next` `down`, Emacs also `ctrl-n` · `search::prev` `up`, Emacs also `ctrl-p` (architect minor 2) · `search::open` `enter` · `search::close` `escape`, `ctrl-g` ·
`search::next_source` `tab` · `search::prev_source` `shift-tab`.

**Escape as Meta (Emacs preset).** No `escape …` rows exist (they would make every Escape wait for GPUI's pending
timeout). Instead the Workspace registers one `cx.intercept_keystrokes` listener at build (keep the `Subscription`; the
closure holds a `WeakEntity<Workspace>`). Interceptors run before key matching, and `cx.stop_propagation()` in one
prevents action dispatch (`app.rs` `intercept_keystrokes`). On every keystroke it first clears the echo area, then:
an unmodified `escape` arms Meta when `event.context_stack` holds no `Input` context (and lets the key through, so
Escape still leaves zen or clears the filter); while armed, the next keystroke with no ctrl/alt/cmd runs
`meta_command(Emacs, key)` through `run_command` if it is `Some` and calls `cx.stop_propagation()`; any other key
disarms. Shift is ignored for non-letter characters (`Esc <` and `Esc >` carry `shift` on most layouts; architect
minor 8) and still disqualifies letters. So `Esc x` is `M-x`, `Esc r` is `M-r`. A `capture_key_down` listener would
never see a bound or pending key (GPUI runs it only after key matching), which is why the interceptor is used.

**Live rebinding.** `Workspace::set_preset(p)` stores the setting, saves it and re-renders; the outer node's key
context becomes `p.tag()`, so only that preset's rows match. Nothing is added to or removed from the keymap.

### Workspace API shared with part B (`en-app`)

```rust
impl Workspace {
    pub fn run_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String>; // Task 2
    pub fn preset(&self) -> Preset;                                                                          // Task 2
    pub fn set_preset(&mut self, p: Preset, cx: &mut Context<Self>);                                          // Task 2
    pub fn message(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>);                         // Task 2: echo area
    pub fn echo(&self) -> Option<&SharedString>;                                                              // Task 2
    pub fn set_theme(&mut self, choice: &str, cx: &mut Context<Self>) -> Result<(), String>;                 // Task 4: applies, saves
    pub fn preview_theme(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String>;                 // Task 4: applies, no save
    pub fn restore_theme(&mut self, cx: &mut Context<Self>);                                                  // Task 4: back to the saved choice
    pub fn set_setting(&mut self, key: &str, value: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String>; // Task 6a
    pub fn open_settings(&mut self, section: Option<Section>, window: &mut Window, cx: &mut Context<Self>);  // Task 5/6
}
pub enum TabContent { Editor(Entity<OrgEditor>), Settings(Entity<SettingsPage>) }  // Task 5; part B adds variants
```

- **Echo area.** `message` sets the one-line text; it is cleared by the next keystroke, in the Workspace's keystroke interceptor (as
  Emacs clears the echo area) or replaced by the next message. Task 2 draws it at the left of the status line; part B's minibuffer takes
  over drawing it when idle (`echo()` is its source).
- **Placeholders.** Until part B lands, each *(B)* command's handler (registered in Task 2) calls
  `message("<name> is not available yet")`. Part B replaces the handler, keeping the id.
- **`run_command` ignores `enabled`** (architect minor 6): keys and `run_command` reach disabled commands, so every
  handler guards itself (e.g. `close_tab` with no tab open does nothing; editor commands with no editor do nothing).
  Only menus and M-x read `enabled`.
- **Settings fields** for `customize-variable`: `settings_page::fields()`, `settings_page::value_text` (Task 6a).
- **Themes** for `load-theme`: `doom::themes()`, `set_theme`, `preview_theme`, `restore_theme` (Tasks 3-4).

---

## Doom theme data (Task 3 types these in; values are GUI hex)

Defaults resolved: every `brighter-*` option off; gruvbox's default (medium) variant; dracula `colorful-headers`
off; nord `region-highlight` default; solarized-dark normal text (fg `839496`); molokai's teal is its green.
Derived colours are computed with: `blend(a, b, t)` = per channel `round(a·t + b·(1−t))` on 0-255 (round half up;
*my call* — doom truncates through `%x`, which can differ by 1); `lighten(c, t) = blend(c, ffffff, 1−t)`;
`darken(c, t) = blend(c, 000000, 1−t)`. The tables already hold the results.

**Palettes** (`base` lists base0…base8):

```
doom-molokai        dark  bg 1c1e1f bg_alt 222323 fg d6d6d4 fg_alt 556172 base 1b2229 151617 1d1f20 2d2e2e 4e4e4e 555556 767679 cfc0c5 ffffff red e74c3c orange fd971f green b6e63e teal b6e63e yellow e2c770 blue 268bd2 dark_blue 727280 magenta fb2874 violet 9c91e4 cyan 66d9ef
doom-one            dark  bg 282c34 bg_alt 21242b fg bbc2cf fg_alt 5b6268 base 1b2229 1c1f24 202328 23272e 3f444a 5b6268 73797e 9ca0a4 dfdfdf red ff6c6b orange da8548 green 98be65 teal 4db5bd yellow ecbe7b blue 51afef dark_blue 2257a0 magenta c678dd violet a9a1e1 cyan 46d9ff
doom-one-light      light bg fafafa bg_alt f0f0f0 fg 383a42 fg_alt c6c7c7 base f0f0f0 e7e7e7 dfdfdf c6c7c7 9ca0a4 383a42 202328 1c1f24 1b2229 red e45649 orange da8548 green 50a14f teal 4db5bd yellow 986801 blue 4078f2 dark_blue a0bcf8 magenta a626a4 violet b751b6 cyan 0184bc
doom-vibrant        dark  bg 242730 bg_alt 2a2e38 fg bbc2cf fg_alt 5d656b base 1c1f24 1c1f24 21272d 23272e 484854 62686e 757b80 9ca0a4 dfdfdf red ff665c orange e69055 green 7bc275 teal 4db5bd yellow fcce7b blue 51afef dark_blue 1f5582 magenta c57bdb violet a991f1 cyan 5cefff
doom-nord           dark  bg 2e3440 bg_alt 272c36 fg eceff4 fg_alt e5e9f0 base 191c25 242832 2c333f 373e4c 434c5e 4c566a 9099ab d8dee9 f0f4fc red bf616a orange d08770 green a3be8c teal 8fbcbb yellow ebcb8b blue 81a1c1 dark_blue 5e81ac magenta b48ead violet 5d80ae cyan 88c0d0
doom-gruvbox        dark  bg 282828 bg_alt 1d2021 fg ebdbb2 fg_alt d5c4a1 base 0d1011 1d2021 282828 3c3836 665c54 7c6f64 928374 d5c4a1 fbf1c7 red fb4934 orange fe8019 green b8bb26 teal 8ec07c yellow fabd2f blue 83a598 dark_blue 458588 magenta b16286 violet d3869b cyan 8ec07c
doom-dracula        dark  bg 282a36 bg_alt 1e2029 fg f8f8f2 fg_alt e2e2dc base 1e2029 282a36 373844 44475a 565761 6272a4 b6b6b2 ccccc7 f8f8f2 red ff5555 orange ffb86c green 50fa7b teal 0189cc yellow f1fa8c blue 61bfff dark_blue 0189cc magenta ff79c6 violet bd93f9 cyan 8be9fd
doom-solarized-dark dark  bg 002b36 bg_alt 00212b fg 839496 fg_alt 657b83 base 073642 03282f 00212c 13383c 56697a 405a61 96a7a9 788484 626c6c red dc322f orange cb4b16 green 859900 teal 35a69c yellow b58900 blue 268bd2 dark_blue 3f88ad magenta d33682 violet 6c71c4 cyan 2aa198
doom-solarized-light light bg fdf6e3 bg_alt eee8d5 fg 556b72 fg_alt 7b8787 base fffbf0 fcf8ed fcf7e8 f2e6ce e1dbcd d6d6d6 96a7a9 788484 626c6c red dc322f orange cb4b16 green 859900 teal 35a69c yellow b58900 blue 268bd2 dark_blue 3f88ad magenta d33682 violet 6c71c4 cyan 2aa198
doom-tokyo-night    dark  bg 1a1b26 bg_alt 13141c fg a9b1d6 fg_alt c0caf5 base 414868 51587a 61698b 71799d 8189af 9099c0 a0aad2 b0bae3 c0caf5 red f7768e orange ff9e64 green 73daca teal 2ac3de yellow e0af68 blue 7aa2f7 dark_blue 565f89 magenta bb9af7 violet 9aa5ce cyan b4f9f8
```

**Semantic colours** (doom's per-theme `highlight`, `comments`, `doc-comments`, `builtin`, `region`, `vertical-bar`):

```
doom-molokai         highlight fd971f comments 555556 doc_comments 808080 builtin fd971f region 4e4e4e vertical_bar 333435
doom-one             highlight 51afef comments 5b6268 doc_comments 84898e builtin c678dd region 42454b vertical_bar 191c20
doom-one-light       highlight 4078f2 comments 9ca0a4 doc_comments 85888b builtin a626a4 region d8d8d8 vertical_bar c9c9c9
doom-vibrant         highlight 51afef comments 62686e doc_comments 7f7f87 builtin c57bdb region 3d4451 vertical_bar 1c1f24
doom-nord            highlight 81a1c1 comments 707888 doc_comments 79808f builtin 81a1c1 region 434c5e vertical_bar 1d2028
doom-gruvbox         highlight fabd2f comments 928374 doc_comments e0d3b9 builtin fe8019 region 504945 vertical_bar 504945
doom-dracula         highlight bd93f9 comments 6272a4 doc_comments 8995bb builtin ffb86c region 44475a vertical_bar 242631
doom-solarized-dark  highlight 268bd2 comments 405a61 doc_comments 35a69c builtin 268bd2 region 073642 vertical_bar 021418
doom-solarized-light highlight 268bd2 comments 96a7a9 doc_comments 35a69c builtin d33682 region d6d1c0 vertical_bar e1dbcd
doom-tokyo-night     highlight b4f9f8 comments 51587a doc_comments 7d829b builtin f7768e region 414868 vertical_bar 252631
```

**Org faces** (doom-themes-base's org/outline faces with each theme's overrides applied; `levels` = outline-1…8):

```
doom-molokai         levels fb2874 fd971f 9c91e4 5ca8dd fc5e97 93c5e9 fd94ba d4e8f6 todo e2c770 done 555556 tag e2c770 date e2c770 block_bg 2d2e2e code fd971f verbatim b6e63e link fd971f drawer 555556 title fd971f ellipsis fd971f
doom-one             levels 51afef c678dd a9a1e1 7dc3f3 d49ae6 a8d7f7 e3bcee dceffc todo 98be65 done 5b6268 tag 84898e date ecbe7b block_bg 23272e code da8548 verbatim 98be65 link 51afef drawer 5b6268 title c678dd ellipsis 5b6268
doom-one-light       levels e45649 da8548 b751b6 709af5 bc5cbb a0bcf9 d393d2 d9e4fc todo 50a14f done 383a42 tag 85888b date 986801 block_bg e7e7e7 code da8548 verbatim 50a14f link 4078f2 drawer 9ca0a4 title a626a4 ellipsis e45649
doom-vibrant         levels 51afef c57bdb a991f1 7dc3f3 d49ce4 a8d7f7 e2bded dceffc todo 7bc275 done 62686e tag 7f7f87 date fcce7b block_bg 202329 code e69055 verbatim 7bc275 link 51afef drawer 62686e title c57bdb ellipsis 62686e
doom-nord            levels 81a1c1 b48ead 5d80ae a1b9d1 c7aac2 c0d0e0 dac7d6 e6ecf3 todo a3be8c done 4c566a tag 79808f date ebcb8b block_bg 373e4c code d08770 verbatim a3be8c link 81a1c1 drawer 707888 title 81a1c1 ellipsis 707888
doom-gruvbox         levels d3869b 8ec07c b8bb26 dc9eaf 8eb68f e5b6c3 b4ceb5 edcfd7 todo b8bb26 done 7c6f64 tag 7c6f63 date b8bb26 block_bg 3c3836 code fe8019 verbatim fabd2f link fabd2f drawer bbd9b0 title fb4934 ellipsis 928374
doom-dracula         levels ff79c6 bd93f9 d4b9fb ffa8da e5d4fd ffc9e8 f5effe ffebf6 todo 50fa7b done 6272a4 tag 8995bb date f1fa8c block_bg 44475a code ffb86c verbatim 50fa7b link bd93f9 drawer 6272a4 title ffb86c ellipsis 6272a4
doom-solarized-dark  levels 268bd2 859900 35a69c 1e6fa8 6a7a00 2a857d 17537e 505c00 todo 859900 done 405a61 tag 35a69c date b58900 block_bg 073642 code cb4b16 verbatim 859900 link 268bd2 drawer 405a61 title 268bd2 ellipsis 405a61
doom-solarized-light levels 268bd2 d33682 6c71c4 5ca8dd de68a1 93c5e9 e99bc1 d4e8f6 todo 859900 done d6d6d6 tag 35a69c date b58900 block_bg faf2da code cb4b16 verbatim 859900 link 268bd2 drawer 96a7a9 title d33682 ellipsis 96a7a9
doom-tokyo-night     levels 7aa2f7 bb9af7 9aa5ce 9bb9f9 ccb3f9 bdd1fb ddcdfb e4ecfd todo 73daca done 9099c0 tag 7d829b date e0af68 block_bg 222531 code ff9e64 verbatim 73daca link b4f9f8 drawer 51587a title f7768e ellipsis 51587a
```

How they were derived (for the reviewer; implementers copy the tables): doom-themes-base gives outline-1…8 =
blue, magenta, violet, lighten(blue .25), lighten(magenta .25), lighten(blue .5), lighten(magenta .5),
lighten(blue .8); org-todo green; org-done = org-headline-done base5; org-tag/org-property-value/
org-special-keyword/org-meta-line doc-comments; org-date yellow; org-block base3; org-code orange; org-verbatim
green; org-link highlight; org-drawer/org-ellipsis comments; org-document-title builtin; org-priority red; org-table
violet. Overrides: molokai (levels 1-2, tag, todo, ellipsis); one-light (levels 1-2, block, ellipsis); vibrant,
solarized-light, tokyo-night (block); gruvbox (levels 1-8, tag, date, drawer, title, verbatim); dracula (levels
1-8); solarized-dark (levels 1-8, block).

**Mapping** (the `Palette` fields and `Face`s, Task 3):

| Use | Source |
|---|---|
| window, editor and tab background | `bg` |
| sidebar, title bar, menu bar, popups, status/echo line, minibuffer, inactive tabs | `bg_alt` |
| text | `fg` |
| muted text (sidebar headings, key labels, annotations) | `doc_comments` |
| borders, splitters | `vertical_bar` |
| accent (active file bar, focus ring, on-chips) | `highlight` |
| selection (selected sidebar row, current menu item, current candidate) | `region` |
| `Face::Heading(l)` | `levels[(l.max(1) - 1) % 8]` (Org cycles level faces after 8) |
| `Face::Stars`, `Comment`, `BlockDelim` | `comments` (`BlockDelim` on `block_bg`) |
| `Face::Ellipsis` | `ellipsis` |
| `Face::Todo` / `Done` / `Priority` / `Tag` chips | text `todo` / `done` / `red` / `tag`; chip bg `blend(text, bg, 0.2)` (*my call*: doom has no chips) |
| `Face::Planning`, `Timestamp` | `date` |
| `Face::KeywordKey`, `PropertyKey`, `PropertyValue` | `doc_comments` |
| `Face::KeywordValue`, `Bold`, `Italic`, `Underline`, `Strike`, `Plain` | `fg` |
| `Face::Title` | `title`, bold |
| `Face::DrawerName` | `drawer` |
| `Face::Block` | `fg` on `block_bg` |
| `Face::Table` | `violet` on `block_bg` |
| `Face::Code` / `Verbatim` | `code` / `verbatim` on `block_bg` |
| `Face::Link` | `link` |
| gpui-kit `ThemeColor` | `background` bg, `foreground` fg, `border` vertical_bar, `muted` block_bg, `muted_foreground` doc_comments, `accent` region, `accent_foreground` fg, `primary` highlight, `title_bar` bg_alt, `title_bar_border` vertical_bar |

Contrast (computed from the tables; WCAG ratio): `fg` on `bg` is ≥ 4.75 in every theme (solarized-dark lowest);
levels 1-3 on `bg` are ≥ 2.71 (one-light lowest). Doom dims done headings and comments on purpose (molokai done on
bg 2.25, solarized-light 1.35); that is kept. Light themes' levels 6-8 are very pale (doom lightens on light
backgrounds too); kept as doom has it.

**Licence notice** (`crates/en-app/licenses/doom-themes-MIT.txt`, verbatim, preceded by the line
`Colour values in crates/en-app/src/doom.rs are from doom-themes (https://github.com/doomemacs/themes).` and a blank line):

```
The MIT License (MIT)

Copyright (c) 2016-2026 Henrik Lissner.

Permission is hereby granted, free of charge, to any person obtaining
a copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to
the following conditions:

The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

Tokyo-night is in the repo (`themes/doom-tokyo-night-theme.el`), so all ten themes are in.

---

### Task 1: en-ext — command registry, presets, checks, key labels

**Files:**
- Modify: `crates/en-ext/src/lib.rs`, `crates/en-ext/tests/keys.rs`; `CLAUDE.md` (plan 3 rules: the Global
  Constraints above, one line each); the sidebar render in `crates/en-app/src/` (wrap the filter
  box in `div().key_context("SidebarFilter")`, so plan 2's `escape_clears_filter_and_chips` keeps passing with the
  new context); any plan 2 test that presses `ctrl-x ctrl-f` for the open dialog presses `ctrl-o` instead, and
  `crates/en-app/tests/open_dialogs.rs`'s binding list (line 69 asserts a `("ctrl-x ctrl-f", "app::open_file")` row;
  it asserts `("ctrl-o", "app::open_file")` instead; architect minor 5)

**Interfaces:**
- Consumes: main's `en-ext` (plan 2 rows, including Tasks 18-19's zen and open rows, kept as built).
- Produces: everything under "Command registry" and "The tables" above. `Command` gains `name`, `description`,
  `in_mx`, `menu`, `enabled` (the old `title` goes; update its users, which are tests only). `default_bindings()`
  now returns `Vec<Binding>`; `en-editor` and `en-app` keep compiling unchanged (`.iter()` on the temporary).

- [ ] **Step 1: Write the failing tests** (`tests/keys.rs`; rewrite `every_binding_names_a_command`: for each preset,
  every row's `command` is a registry id or `"zed::NoAction"`, and its context is one of `Workspace`, `OrgEditor`,
  `SidebarFilter > Input`, `Minibuffer > Input`, `SearchOverlay > Input` (drop the 'every command is bound' half)):
  - `no_conflicts_in_any_preset`: `conflicts(&bindings(p))` is empty for each `p` in `Preset::ALL`.
  - `no_shadowing_in_any_preset`: `shadowed(&bindings(p))` is empty for each preset; and
    `shadowed(&[row("ctrl-p","editor::up","OrgEditor"), row("ctrl-p","search::files","Workspace")])`
    `== [("ctrl-p","editor::up","search::files")]`.
  - `no_prefix_clash_in_any_preset`: empty for each preset; and `prefix_clashes` of `escape`/`app::x`/`Workspace`
    with `escape x`/`app::y`/`Workspace` is `[("escape","escape x")]`, while the same pair in `OrgEditor` and
    `Minibuffer > Input` is empty (not one path).
  - `every_binding_parses`: `check_keys(b.keys)` is `Ok` for every row of every preset; `check_keys("ctrl-")`,
    `check_keys("hyper-x")`, `check_keys("ctrl-x  f")` are `Err`.
  - `names_are_unique_and_kebab`: every `name` is unique and matches `[a-z0-9-]+`; `command_by_name("narrow-to-subtree")`
    is `editor::narrow_subtree`.
  - `format_keys_per_preset`: Emacs `"ctrl-x ctrl-f"`→`"C-x C-f"`, `"alt-x"`→`"M-x"`, `"ctrl-\\"`→`"C-\\"`,
    `"alt-<"`→`"M-<"`, `"f11"`→`"<f11>"`, `"alt-left"`→`"M-<left>"`, `"pageup"`→`"<prior>"`; Windows
    `"ctrl-shift-p"`→`"Ctrl+Shift+P"`, `"ctrl-x n s"`→`"Ctrl+X N S"`, `"alt-left"`→`"Alt+Left"`, `"ctrl-,"`→`"Ctrl+,"`;
    macOS `"cmd-shift-p"`→`"⇧⌘P"`, `"ctrl-cmd-f"`→`"⌃⌘F"`, `"cmd-,"`→`"⌘,"`.
  - `key_label_uses_first_row`: `key_label(Emacs,"mb::execute_command") == Some("M-x")`;
    `key_label(Windows,"mb::execute_command") == Some("Ctrl+Shift+P")`; `key_label(Emacs,"editor::up") == Some("<up>")`;
    `key_label(Windows,"mb::find_file") == None`; `key_label(Emacs,"app::undo") == None`.
  - `meta_command_is_emacs_only`: `meta_command(Emacs,"x") == Some("mb::execute_command")`,
    `meta_command(Emacs,"r") == Some("search::headings")`, `meta_command(Windows,"x") == None`.
  - `windows_drops_emacs_motions`: no Windows or macOS row has keys in `ctrl-p ctrl-n ctrl-b ctrl-f ctrl-a ctrl-e
    ctrl-v alt-v alt-< alt->` in context `OrgEditor`.
  - `menus_follow_the_design`: labels of `menu_items(File)` are `["Open File…","Open Folder…","Close Tab","Settings","Quit"]`;
    Edit `["Undo","Cut","Copy","Paste","Select All","Find in Files"]` with the first five `When::Never`; View
    `["Sidebar","Properties Panel","Show Markup","Zen"]`; Go `["Back","Forward","Go to Heading","Go to File","Switch Tab","Execute Command"]`;
    Help `["Keyboard Shortcuts","About"]`.
  - `emacs_keeps_plan2_keys`: every row of main's plan 2 `default_bindings()` (list them in the test as literals)
    is in `bindings(Emacs)`, with two named exceptions: Task 19's `ctrl-x ctrl-f` → `app::open_file` row is removed
    (that key is `mb::find_file` now; `app::open_file` keeps `ctrl-o`), and `app::clear_filter`'s context is
    `SidebarFilter > Input` instead of `Workspace > Input`. The test lists main's rows minus those two.
- [ ] **Step 2:** Run `cargo test -p en-ext`. Expected: FAIL.
- [ ] **Step 3:** Implement the tables exactly as in Shared interfaces (a common slice for rows that are the same
  in all presets, plus one slice per preset; `bindings(p)` concatenates them in the order of the tables).
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(ext): command registry with Emacs, Windows and macOS presets`.

### Task 2: en-app — binding every preset, live switching, run_command, echo area, Escape as Meta

**Files:**
- Create: `crates/en-app/src/commands.rs`, `crates/en-app/tests/keys.rs`
- Modify: `crates/en-app/src/{workspace.rs, settings.rs, lib.rs}`, `crates/en-editor/src/actions.rs`,
  `crates/en-editor/tests/keys.rs`

**Interfaces:**
- Consumes: Task 1's registry; `OrgEditor`'s focus handle; plan 2's status line.
- Produces: `run_command`, `preset`, `set_preset`, `message`, `echo` (Shared interfaces);
  `Settings.preset: Preset` (`#[serde(with = "preset_serde")]`: written as `Preset::id`, an unknown or non-string
  value reads as `Preset::Emacs`); the `app`/`search`/`mb` actions for every registry id, with the placeholder
  handlers for *(B)* ids and handlers for `app::settings` (Task 5 fills it; until then a placeholder),
  `app::quit` (`cx.quit()`), `app::about` (`message("emacsnext <CARGO_PKG_VERSION> — themes from doom-themes (MIT), fonts iA Writer (OFL)")`),
  `app::describe_bindings` (placeholder until Task 5), `app::toggle_sidebar` (placeholder until Task 7a), the `app::menu_*` and `app::menu_bar_open` actions (placeholders until
  Task 7a), `app::undo`…`app::select_all` (no handler).
  **Actions declared in `commands.rs`** (architect minor 12; ids that plan 2 already declares and handles, such as
  `app::open_file`, `app::open_folder`, `app::close_tab`, `app::toggle_properties`, `app::toggle_markup`,
  `app::toggle_zen`, `app::leave_zen`, `app::back`, `app::forward`, `app::next_tab`, `app::prev_tab` and
  `app::clear_filter`, are kept as built; the implementer greps main's `actions!` to see which exist). New in this task:
  - placeholder handler (`message("<name> is not available yet")`): `search::text`, `search::headings`, `search::files`,
    `mb::execute_command`, `mb::switch_buffer`, `mb::find_file`, `mb::open_folder`, `mb::consult_line`,
    `mb::consult_outline`, `mb::load_theme`, `mb::describe_key`, `mb::describe_command`, `mb::customize_variable`,
    `app::settings`, `app::describe_bindings`, `app::toggle_sidebar`, `app::menu_bar_open`, `app::menu_file`,
    `app::menu_edit`, `app::menu_view`, `app::menu_go`, `app::menu_help`;
  - real handler: `app::quit`, `app::about`;
  - declared, no handler until part B: `search::next`, `search::prev`, `search::open`, `search::close`,
    `search::next_source`, `search::prev_source`, `mb::next`, `mb::prev`, `mb::page_down`, `mb::page_up`, `mb::first`,
    `mb::last`, `mb::insert`, `mb::accept`, `mb::accept_input`, `mb::quit`, `mb::history_prev`, `mb::history_next`,
    `mb::embark_act`, `mb::embark_collect` (`mb::backspace` is declared in Task 12b-1);
  - declared, never handled in plan 3: `app::undo`, `app::cut`, `app::copy`, `app::paste`, `app::select_all`.
  ```rust
  pub fn en_app::commands::bind_all(cx: &mut App);   // every row of every preset except editor::, predicate "<tag> > <context>"
  pub fn en_editor::bind_keys(cx: &mut App);          // now: editor:: rows of every preset, same predicate rule
  ```
  The Workspace render wraps its root in `div().key_context(self.preset().tag())`; the existing `Workspace` node is
  its only child.

- [ ] **Step 1: Write the failing tests** (`tests/keys.rs`, headless, windows via `gpui_kit::open_window`, data dir a
  tempdir; the editor opens `"* A\n** A1\nbody\n* B\n"` with SHOW ALL):
  - `every_preset_row_loads`: for each preset and row, `cx.build_action(command)` is `Ok` and
    `KeyBinding::load(keys, action, Some(pred), false, None, cx)` is `Ok`.
  - `preset_switch_rebinds_live`: Emacs: `ctrl-n` moves the point from line 0 to line 1. `set_preset(Windows)`:
    `ctrl-n` leaves the point where it is; `ctrl-p` puts `"search-files is not available yet"` in `echo()`;
    `tab` on `* A` still folds it (rows shrink); in the sidebar filter typing `a`, `b`, `backspace` leaves `"a"`.
    `set_preset(Emacs)`: `ctrl-n` moves again. The saved settings file has `"preset": "emacs"`.
  - `unknown_preset_falls_back`: a settings file `{"preset": "vim"}` loads as `Preset::Emacs`, and `save` is `Ok`.
  - `run_command_reaches_editor`: focus the filter input, point on `** A1`; `run_command("editor::narrow_subtree")`
    is `Ok` and `narrow_bar()` is `Some`; `run_command("nope::x")` is `Err`.
  - `escape_x_runs_mx`: Emacs preset, keys `escape` then `x`: `echo()` is `"execute-extended-command is not available yet"`.
    Windows preset, same keys: `echo()` is `None`.
  - `escape_then_modified_key_is_normal`: `escape`, `ctrl-n`: the point moves one line; `echo()` is `None`.
  - `message_clears_on_next_key`: `message("Saved settings")`; `echo()` is `"Saved settings"`; press `down`: `None`.
  - `escape_in_filter_does_not_arm`: Emacs preset, focus the filter box, keys `escape` then `x`: the filter text is
    `"x"` and `echo()` is `None`.
  - `clear_filter_still_works`: type `ab` in the filter, `escape`: the filter is empty (the row now in
    `SidebarFilter > Input`).
- [ ] **Step 2:** Run `cargo test -p en-app --test keys`. Expected: FAIL.
- [ ] **Step 3:** Implement.
  - `run_command`: build the action (Err with the GPUI error text). For an `editor::` id, focus the active editor's
    focus handle (Err `"no editor"` if there is none). For any other id, keep the current focus when
    `self.focus.contains_focused(window, cx)`; otherwise focus the Workspace's handle. Then `window.dispatch_action`
    (deferred, so calling it from inside a Workspace update is safe). It does not check `enabled` (handlers guard
    themselves).
  - Escape as Meta and the echo clear live in the Workspace's keystroke interceptor (Shared interfaces); no
    `capture_key_down` is used for them.
  - Replace the body of `en_app::bind_keys` (keep the name and its re-export; it stays the one entry point for
    `main.rs` and every test) with `commands::bind_all(cx); en_editor::bind_keys(cx);`. Remove the old single-table
    binder in `workspace.rs`.
  - In `en-editor/tests/keys.rs`, `open` builds a small wrapper view whose root is
    `div().key_context("preset_emacs").size_full().child(editor)`; the tests are otherwise unchanged and must stay
    green.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): presets bound live, run_command, echo area, Escape as Meta`.

### Task 3: doom themes — data, mapping, editor theme as data

**Files:**
- Create: `crates/en-app/src/doom.rs`, `crates/en-app/tests/doom.rs`
- Modify: `crates/en-app/src/theme.rs`, `crates/en-app/tests/theme.rs`, `crates/en-editor/src/theme.rs` and every
  en-editor/en-app test helper that builds an `EditorTheme`

**Interfaces:**
- Consumes: the three data tables and the mapping table above; `org_view::Face`.
- Produces:
  ```rust
  // en_app::doom
  pub struct Pal { pub bg: u32, pub bg_alt: u32, pub fg: u32, pub fg_alt: u32, pub base: [u32; 9], pub red: u32, pub orange: u32,
                   pub green: u32, pub teal: u32, pub yellow: u32, pub blue: u32, pub dark_blue: u32, pub magenta: u32, pub violet: u32, pub cyan: u32 }
  pub struct Sem { pub highlight: u32, pub comments: u32, pub doc_comments: u32, pub builtin: u32, pub region: u32, pub vertical_bar: u32 }
  pub struct OrgFaces { pub levels: [u32; 8], pub todo: u32, pub done: u32, pub tag: u32, pub date: u32, pub block_bg: u32, pub code: u32,
                        pub verbatim: u32, pub link: u32, pub drawer: u32, pub title: u32, pub ellipsis: u32 }
  pub struct DoomTheme { pub id: &'static str, pub name: &'static str, pub dark: bool, pub pal: Pal, pub sem: Sem, pub org: OrgFaces }
  pub fn themes() -> &'static [DoomTheme];          // the ten, in the tables' order
  pub fn theme(id: &str) -> Option<&'static DoomTheme>;
  pub fn blend(a: u32, b: u32, t: f32) -> u32;  pub fn lighten(c: u32, t: f32) -> u32;  pub fn darken(c: u32, t: f32) -> u32;
  pub fn contrast(a: u32, b: u32) -> f32;           // WCAG 2 ratio
  // en_app::theme
  pub struct Palette { pub id: &'static str, pub dark: bool, pub bg: Hsla, pub bg_alt: Hsla, pub fg: Hsla, pub muted: Hsla, pub border: Hsla,
                       pub accent: Hsla, pub selection: Hsla, pub headings: [Hsla; 8], pub org: OrgColors /* every Face colour and chip bg of the mapping */ }
  pub fn palette_of(t: &DoomTheme) -> Palette;
  pub fn editor_theme(p: &Palette, size: Pixels) -> en_editor::EditorTheme;   // line height = round(size × 1.625)
  // en_editor::theme
  pub type Faces = Rc<dyn Fn(Face) -> (Hsla, Option<Hsla>, FontWeight, bool)>;
  pub struct EditorTheme { …, pub faces: Faces, pub heading_colors: [Hsla; 8] }   // was a fn pointer and [Hsla; 4]
  impl OrgEditor { pub fn set_theme(&mut self, t: EditorTheme, cx: &mut Context<Self>); } // restyles and remeasures every row, like set_display
  ```
  `EditorTheme::heading(level)` takes `heading_colors[(level.max(1) - 1) % 8]`; size multiple and weight unchanged.
  Until Task 4, `theme::install` maps the old `Scheme`: `Dark` → `doom-molokai`, `Light` → `doom-one-light`,
  `System` → by `cx.window_appearance()`.

- [ ] **Step 1: Write the failing tests** (`tests/doom.rs`, plain tests):
  - `ten_themes_in_order`: ids `["doom-molokai","doom-one","doom-one-light","doom-vibrant","doom-nord","doom-gruvbox","doom-dracula","doom-solarized-dark","doom-solarized-light","doom-tokyo-night"]`;
    `dark` false only for `doom-one-light` and `doom-solarized-light`.
  - `spot_values`: molokai `bg 0x1c1e1f`, `org.levels[0] 0xfb2874`; gruvbox `bg 0x282828`, `bg_alt 0x1d2021`;
    solarized-dark `fg 0x839496`; tokyo-night `sem.highlight 0xb4f9f8`; dracula `org.levels[2] 0xd4b9fb`.
  - `derived_colours_follow_formula`: `lighten(0x51afef, 0.25) == 0x7dc3f3`; `darken(0x268bd2, 0.2) == 0x1e6fa8`;
    `blend(0xb58900, 0xfdf6e3, 0.04) == 0xfaf2da`; `darken(0x928374, 0.15) == 0x7c6f63`;
    doom-one `org.levels[3] == lighten(pal.blue, 0.25)`.
  - `body_and_heading_contrast`: in every theme `contrast(fg, bg) >= 4.5` and `contrast(levels[i], bg) >= 2.5` for
    `i` in 0..3.
  - `derived_table_values_equal_formula` (architect minor 10; catches a rounding off-by-one in f32 `blend`): for every
    theme except gruvbox, dracula and solarized-dark (their levels are overridden), `levels[3..8]` equal
    `lighten(blue,.25)`, `lighten(magenta,.25)`, `lighten(blue,.5)`, `lighten(magenta,.5)`, `lighten(blue,.8)` computed
    from that theme's own `pal`.
  - `chip_backgrounds_blend`: `palette_of(molokai).org` TODO chip bg equals `blend(0xe2c770, 0x1c1e1f, 0.2)`.
  - `heading_colours_cycle_after_eight` (en-editor): with `heading_colors` set to 8 distinct colours,
    `heading(9).1 == heading(1).1` and `heading(8).1 == heading_colors[7]`.
  - Replace `tests/theme.rs` `palette_contrast` with `faces_map_per_table`: for doom-one, `faces(Face::Heading(2)).0`
    is `0xc678dd`, `faces(Face::Code)` is `(0xda8548, Some(0x23272e), _, true)`, `faces(Face::Timestamp).0` is
    `0xecbe7b`, `faces(Face::Link).0` is `0x51afef` (compare through `Hsla::from(rgb(..))`).
  - en-editor `set_theme_restyles` (headless): `set_theme` with a theme whose level-1 colour differs; the `* A` row's
    first run colour changes on the next frame.
- [ ] **Step 2:** Run `cargo test -p en-app -p en-editor`. Expected: FAIL.
- [ ] **Step 3:** Implement: type the tables into `doom.rs` as `const` data; build `faces` as a closure over the
  `Palette`; replace `palette(dark)` and its callers.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(theme): ten doom themes with doom's Org faces`.

### Task 4: theme switching, System mode, text size, settings migration, licence notice

**Files:**
- Create: `crates/en-app/licenses/doom-themes-MIT.txt` (text above), `crates/en-app/tests/theme_switch.rs`
- Modify: `crates/en-app/src/{settings.rs, theme.rs, workspace.rs, doom.rs, lib.rs}`, `crates/en-app/tests/settings.rs`,
  `tools/run-windows.sh` (copy `crates/en-app/licenses/` next to the exe)

**Interfaces:**
- Consumes: Task 3's `doom`, `palette_of`, `editor_theme`, `set_theme`; Task 2's `message`.
- Produces:
  - Settings: remove `scheme` and `Scheme`. Add `theme: String` (default `"system"`), `theme_dark: String`
    (default `"doom-molokai"`), `theme_light: String` (default `"doom-one-light"`), `text_size: f32` (default 16,
    clamped 12..=28). Ids are strings, so an unknown one never fails to parse.
  - Migration in `load`: parse to `serde_json::Value` first; if the object has no `"theme"` and has `"scheme"`, set
    `"theme"` to `"system"` / `"doom-molokai"` / `"doom-one-light"` for `"system"` / `"dark"` / `"light"`. The old
    `"scheme"` key stays in `extra`.
  ```rust
  pub fn theme::resolve(s: &Settings, os_dark: bool) -> &'static DoomTheme; // "system" → theme_dark/theme_light by os_dark; unknown id → doom-molokai (dark slot) or doom-one-light (light slot)
  pub fn theme::install(cx: &mut App, t: &DoomTheme, s: &Settings);       // ThemeColor per the mapping; sets Global ActiveTheme(Palette)
  pub const doom::LICENSE: &str = include_str!("../licenses/doom-themes-MIT.txt");
  impl Workspace {
      pub fn set_theme(…); pub fn preview_theme(…); pub fn restore_theme(…);   // Shared interfaces
      pub fn appearance_changed(&mut self, os_dark: bool, cx: &mut Context<Self>); // re-resolves when theme == "system"
      pub fn theme_id(&self) -> &'static str;                                     // the resolved theme's id
  }
  ```
  - `set_theme(choice)`: `choice` is `"system"` or a theme id (Err `"no theme <choice>"` otherwise); stores it,
    saves, installs, calls `set_theme` on every open editor, `cx.notify()`, and `message("Theme: <name>")`.
    `preview_theme` does the same without storing or saving; `restore_theme` re-installs the stored choice.
  - System: `Workspace::build` registers `window.observe_window_appearance` → `appearance_changed(matches!(window.appearance(), Dark | VibrantDark))`.
  - `text_size` drives `editor_theme(p, px(text_size))` for every new and open editor.

- [ ] **Step 1: Write the failing tests:**
  - `tests/settings.rs` `old_scheme_migrates`: `{"scheme":"dark","root":"/x"}` loads with `theme == "doom-molokai"`;
    `{"scheme":"light"}` → `"doom-one-light"`; `{"scheme":"system"}` → `"system"`; `{"scheme":"dark","theme":"doom-nord"}`
    → `"doom-nord"`.
  - `unknown_ids_fall_back_and_save`: `{"theme":"doom-nope","theme_dark":"x"}` loads; `resolve(&s, true).id` is
    `"doom-molokai"`; `save` is `Ok` and the file still has `"theme": "doom-nope"`.
  - `resolve_follows_system`: `theme = "system"`, `theme_dark = "doom-nord"`, `theme_light = "doom-solarized-light"`:
    `resolve(&s, true).id == "doom-nord"`, `resolve(&s, false).id == "doom-solarized-light"`.
  - `text_size_is_clamped`: `{"text_size": 99}` loads as 28.0; `{"text_size": -1}` as 12.0.
  - `license_is_bundled`: `doom::LICENSE` contains `"Copyright (c) 2016-2026 Henrik Lissner."` and `"MIT"`.
  - Headless `tests/theme_switch.rs`:
    - `set_theme_applies_and_saves`: `set_theme("doom-dracula")`; `theme_id()` is `"doom-dracula"`; the open editor's
      level-1 colour is `0xff79c6`; the settings file has `"theme": "doom-dracula"`; `echo()` is `"Theme: Doom Dracula"`.
    - `preview_then_restore`: stored `doom-one`; `preview_theme("doom-gruvbox")` → `theme_id() == "doom-gruvbox"`
      and the file still says `doom-one`; `restore_theme` → `"doom-one"`.
    - `system_follows_appearance`: `theme = "system"`; `appearance_changed(false)` → `theme_id() == "doom-one-light"`;
      `appearance_changed(true)` → `"doom-molokai"`.
    - `bad_theme_is_err`: `set_theme("nope")` is `Err` and changes nothing.
- [ ] **Step 2:** Run `cargo test -p en-app`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(theme): theme switching, System mode, text size, settings migration`.

### Task 5: tabs that are not files, and the Settings tab shell

**Files:**
- Create: `crates/en-app/src/settings_page.rs` (a stub view: the title "Settings" and nothing else; Task 6b fills it)
- Modify: `crates/en-app/src/{dock.rs, workspace.rs, tab_strip.rs, nav.rs, view_memory.rs}` (every place that
  assumes a tab holds an `OrgEditor`), `crates/en-app/tests/tabs.rs`

**Interfaces:**
- Consumes: dock's tab model (today `editor: Entity<OrgEditor>` per tab).
- Produces:
  ```rust
  pub enum TabContent { Editor(Entity<OrgEditor>), Settings(Entity<SettingsPage>) }   // part B adds variants
  impl TabContent { pub fn editor(&self) -> Option<&Entity<OrgEditor>>; pub fn title(&self, cx: &App) -> SharedString; pub fn focus_handle(&self, cx: &App) -> FocusHandle; }
  pub enum Section { Appearance, Keys, Files, Sidebar, Startup }       // in settings_page.rs
  impl Workspace { pub fn open_settings(&mut self, section: Option<Section>, window: &mut Window, cx: &mut Context<Self>); }
  ```
  - `open_settings`: one Settings tab at most; it is focused if open, else opened in the active group. `app::settings`
    calls `open_settings(None)`; `app::describe_bindings` calls `open_settings(Some(Section::Keys))`.
  - `Workspace::editor()` is the active tab's editor or `None`. `tab_paths` and `active_path` skip non-editor tabs;
    back/forward history records only editor positions; fold memory and the properties panel ignore the Settings
    tab; editor commands with no active editor do nothing (`run_command` returns Err `"no editor"`).

- [ ] **Step 1: Write the failing tests** (`tests/tabs.rs`, headless):
  - `settings_tab_opens_once`: `run_command("app::settings")` twice → one tab titled `"Settings"`, active.
  - `settings_tab_is_not_a_file`: with a file tab and the Settings tab active, `active_path()` is `None`,
    `tab_paths()` has only the file, `editor()` is `None`, and `ctrl-x n s` does nothing (no panic).
  - `close_and_cycle_include_settings`: `ctrl-tab` from the file tab reaches the Settings tab; `ctrl-w` closes it;
    the file tab is active again.
  - `back_skips_settings`: open file A, jump to a heading, open Settings, `alt-left` → file A's tab is active.
- [ ] **Step 2:** Run `cargo test -p en-app`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): non-file tabs and the Settings tab`.

### Task 6a: settings fields and set_setting

**Files:**
- Modify: `crates/en-app/src/settings_page.rs`, `crates/en-app/src/workspace.rs`
- Create: `crates/en-app/tests/settings_page.rs`

**Interfaces:**
- Consumes: Task 4's settings fields and theme API, Task 2's `set_preset` and `message`, Task 5's tab;
  `en_ext::{bindings, commands, format_keys}`; plan 2's `open_folder` dialog seam (Task 19).
- Produces:
  ```rust
  pub enum FieldKind { Bool, Number { min: f32, max: f32, step: f32 }, Choice(&'static [(&'static str, &'static str)]) /* (value, label) */, Theme, Path }
  pub struct Field { pub key: &'static str, pub section: Section, pub label: &'static str, pub help: &'static str, pub kind: FieldKind }
  pub fn fields() -> &'static [Field];
  pub fn value_text(s: &Settings, key: &str) -> Option<String>;     // the current value as the page shows it
  pub fn key_rows(p: Preset) -> Vec<(String /* name */, String /* keys, joined ", " */, &'static str /* description */)>;
  impl Workspace { pub fn set_setting(&mut self, key: &str, value: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String>; }
  ```
  `fields()` in order (key, section, label, kind):
  `theme` Appearance "Theme" Theme (`"system"` or a theme id) · `theme_dark` Appearance "Dark theme (System)" Theme ·
  `theme_light` Appearance "Light theme (System)" Theme · `text_size` Appearance "Text size" Number 12..28 step 1 ·
  `measure_px` Appearance "Text width" Number 480..1200 step 20 · `show_markup` Appearance "Show markup" Bool ·
  `fade` Appearance "Fade in zen" Bool · `preset` Keys "Key preset" Choice `emacs/Emacs, windows/Windows, macos/macOS` ·
  `root` Files "Root folder" Path · `sidebar_counts` Sidebar "Counts" Choice (the three `Counts` values as serde
  writes them, labels "Off", "Headings", "Words") · `sidebar_w` Sidebar "Width" Number 160..480 step 10 ·
  `default_fold` Startup "Default fold" Choice `overview/Overview, content/Contents, showall/Show all, showeverything/Show everything`.
  - `set_setting` parses `value` for the field's kind (Err `"bad value for <key>: <value>"`, Err `"no setting <key>"`),
    applies it live (theme via `set_theme`, preset via `set_preset`, root as Task 19's open-folder path does,
    `show_markup`/`text_size`/`measure_px` on every editor, sidebar fields on the sidebar), saves through
    `settings::save`, and calls `message("Saved settings")` (the theme keeps its own message).
  - Page layout: a scrolling column, the text column width; a heading per section; one row per field: label, help
    in `muted`, control on the right. Bool → gpui-component `Switch`; Number → "−" / value / "+" buttons stepping by
    `step`; Choice and Theme → a button showing the current label that opens a `PopupMenu` of the values (Theme: "System"
    then the ten names, each with a 10 px swatch of its `bg` and `levels[0]`); Path → the path text and a "Change…"
    button (`app::open_folder`). The Keys section ends with the read-only table `key_rows(active preset)` (name, keys
    in that preset's notation, description), all commands with `in_mx`, sorted by name. `theme_dark`/`theme_light`
    rows show only when `theme == "system"`. `open_settings(Some(section))` scrolls that section's heading to the top.
  - The page's controls call `set_setting`; nothing else writes settings.
  - Task 6a builds `fields`, `value_text`, `key_rows` and `set_setting`; Task 6b draws the page.

- [ ] **Step 1: Write the failing tests** (`tests/settings_page.rs`):
  - `fields_cover_the_design`: sections in `fields()` order are Appearance ×7, Keys ×1, Files ×1, Sidebar ×2, Startup ×1;
    keys are unique.
  - `value_text_per_kind`: defaults give `theme` → `"System"`, `text_size` → `"16"`, `show_markup` → `"Off"`,
    `preset` → `"Emacs"`, `default_fold` → `"Overview"`.
  - `key_rows_use_the_preset`: `key_rows(Emacs)` row `"narrow-to-subtree"` has keys `"C-x n s"`; `key_rows(MacOs)` row
    `"execute-extended-command"` has `"⇧⌘P"`; no row for `previous-line` (motions are `in_mx: false`).
  - Headless `set_setting_applies_live_and_saves`: `set_setting("show_markup","true")` → `show_markup()` and the file
    say true and `echo()` is `"Saved settings"`; `set_setting("preset","windows")` → `preset() == Windows`;
    `set_setting("text_size","40")` is `Err`; `set_setting("nope","1")` is `Err`; after the errors the file is unchanged.
- [ ] **Step 2:** Run `cargo test -p en-app --test settings_page`. Expected: FAIL.
- [ ] **Step 3:** Implement `fields`, `value_text`, `key_rows`, `set_setting`.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): settings fields and set_setting`.

### Task 6b: settings page render

**Files:**
- Modify: `crates/en-app/src/settings_page.rs`, `crates/en-app/tests/settings_page.rs`

**Interfaces:**
- Consumes: Task 6a's `fields`, `value_text`, `key_rows`, `set_setting`; Task 5's Settings tab and `open_settings`.
- Produces: the page as laid out under Task 6a (Page layout); `SettingsPage::scroll_target(&self) -> Option<Section>` (test accessor).

- [ ] **Step 1: Write the failing tests** (headless, `tests/settings_page.rs`):
  - `page_rows_render`: open Settings; the page's drawn text (debug id `settings-row-<key>`) contains a row for
    each visible field; with `theme = "doom-one"` the `theme_dark` row is absent; after `set_setting("theme","system")` it is present.
  - `describe_bindings_opens_keys`: `run_command("app::describe_bindings")` → Settings tab active and the
    page's scroll target is `Section::Keys`.
  - `a_switch_click_saves`: click the `show_markup` row's switch → `show_markup()` is true and the file says so.
- [ ] **Step 2:** Run `cargo test -p en-app`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): settings page`.

### Task 7a: menu rows, menu state, Alt tap, sidebar toggle

**Files:**
- Create: `crates/en-app/src/menu_bar.rs` (rows, `AltTap`; Task 7b adds the drawing), `crates/en-app/tests/menu_bar.rs`
- Modify: `crates/en-app/src/{workspace.rs, settings.rs}` (`sidebar_visible`, the keystroke interceptor, menu state)

**Interfaces:**
- Consumes: `en_ext::{menu_items, key_label, When, Check, Menu}`; Task 2's actions, preset, `run_command` and keystroke
  interceptor; Task 4's `set_theme`; zen state (Task 18); the sidebar render.
- Produces:
  ```rust
  pub struct MenuRow { pub label: String, pub key: Option<String>, pub enabled: bool, pub checked: bool, pub separator_before: bool, pub command: &'static str }
  impl Workspace {
      pub fn menu_rows(&self, m: Menu, cx: &App) -> Vec<MenuRow>;   // registry + active preset + state (When, Check)
      pub fn open_menu(&mut self, m: Option<Menu>, window: &mut Window, cx: &mut Context<Self>); // state only here; Task 7b draws it
      pub fn opened_menu(&self) -> Option<Menu>;
      pub fn sidebar_visible(&self) -> bool;
  }
  pub struct AltTap { /* pure */ }
  impl AltTap { pub fn modifiers(&mut self, alt: bool, others: bool) -> bool /* true = a lone Alt was released */; pub fn key(&mut self); }
  ```
  - `app::toggle_sidebar` (placeholder since Task 2) now hides and shows the sidebar; setting `sidebar_visible: bool`
    (default `true`), saved through `settings::save`.
  - `When`: `HasTab` = a tab is open; `CanGoBack`/`CanGoForward` = `can_go_back()`/`can_go_forward()`; `Never` = disabled.
    `Check`: sidebar visible, properties panel open, `show_markup`, zen on.
  - `app::menu_bar_open` (F10) opens File; `app::menu_file`…`menu_help` open their menu. While a menu is open, the
    Workspace's keystroke interceptor closes it on an unmodified `escape`, stops the key and does not arm Meta. In the Windows preset a
    lone Alt tap (`AltTap::modifiers` fed from `window.on_modifiers_changed`, `AltTap::key` from the Workspace's
    keystroke interceptor, which sees every keystroke, bound ones included) opens File; in Emacs and macOS it does
    nothing. (Architect minor 11, not adopted: GPUI also reports a lone-modifier release as a keystroke `alt`
    (`window.rs:6278-6310`), which could replace `on_modifiers_changed`; the `AltTap` pure state machine and its test
    stay as written.)

- [ ] **Step 1: Write the failing tests:**
  - `alt_tap_state_machine` (plain): `modifiers(true,false)` then `modifiers(false,false)` → second returns true;
    with `key()` between → false; `modifiers(true,true)` (Ctrl held too) then release → false.
  - Headless `menu_rows_follow_preset`: Emacs, File rows: labels as Task 1, `key` of "Open File…" is `Some("C-o")`,
    "Settings" is `None`, "Quit" is `Some("C-x C-c")`; after `set_preset(Windows)`: "Settings" is `Some("Ctrl+,")`.
  - Headless `toggle_sidebar_hides_and_saves`: `run_command("app::toggle_sidebar")` → the sidebar is not drawn and
    the settings file has `"sidebar_visible": false`; again → drawn, `true`.
  - Headless `menu_state_flags`: no tab open → "Close Tab" disabled; open a file → enabled; View "Show Markup"
    `checked == show_markup()`; Go "Back" disabled before any jump.
  - Headless `f10_opens_file_menu`: press `f10` → `opened_menu() == Some(Menu::File)`; `escape` → `None`.
  - Headless `alt_letter_only_in_windows`: Windows preset, `alt-v` → `Some(Menu::View)`; Emacs preset, the point on the
    last line of a 200-line SHOW ALL file, `alt-v` → the point moves up and `opened_menu()` is `None`.
- [ ] **Step 2:** Run `cargo test -p en-app --test menu_bar`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): menu rows, menu state, Alt tap and sidebar toggle`.

### Task 7b: the drawn menu bar, popup menus, Theme submenu, zen strip

**Files:**
- Modify: `crates/en-app/src/{menu_bar.rs, title_bar.rs, workspace.rs}`, `crates/en-app/tests/menu_bar.rs`

**Interfaces:**
- Consumes: Task 7a's `menu_rows`, `open_menu`, `opened_menu`; `doom::themes()`; Task 4's `set_theme`; zen state
  (Task 18); gpui-component `PopupMenu` (`PopupMenu::build`, `.item(PopupMenuItem::element(builder).action(action)
  .checked(checked).disabled(disabled))` (all public; `popup_menu.rs:86, 146-181`; the check column is drawn for an
  item whose `checked` is true, `popup_menu.rs:1320`), `submenu`, `separator`, `action_context(handle)`;
  `gpui-component-0.9.0/src/menu/popup_menu.rs`). Element items are used because gpui-component's own key label
  (`Kbd`) prints only the first stroke in platform style.
- Produces: the bar drawn in the title bar (debug id `menu-bar`) and the popups; no new public API.
  - The bar: five text buttons ("File" "Edit" "View" "Go" "Help", UI font 13 px, `muted`, `fg` on hover, `occlude()`)
    at the left of the title bar; no icons (*my call*). A click opens that menu as a `PopupMenu` anchored under the
    button (`open_menu(Some(m))`; dismissing the popup calls `open_menu(None)`); `action_context` is the active
    editor's focus handle, else the Workspace's. Each row comes from `menu_rows`: label left, key label right in
    `muted`, check mark for `checked`, greyed when `!enabled`. View ends with a `Theme` submenu: "System" then the ten
    theme names; the current choice checked; choosing one calls `set_theme`.
  - Zen hides the title bar: while zen is on and a menu is opened (F10, Alt), the bar is drawn as a strip at the top
    of the window (`bg_alt`, the bar's height) until the menu closes. *My call.*

- [ ] **Step 1: Write the failing tests** (headless, `tests/menu_bar.rs`):
  - `menu_click_runs_command`: open View, click the "Show Markup" item → `show_markup()` flips; open
    View ▸ Theme, click "Doom Nord" → `theme_id() == "doom-nord"`.
  - `disabled_edit_items_do_nothing`: open Edit, click "Cut" → the menu stays open or closes, but no action
    is dispatched (`echo()` is `None`, the document and settings file are unchanged).
  - `f10_in_zen_shows_the_bar`: zen on (title bar hidden); `f10` → `opened_menu() == Some(Menu::File)` and the
    bar strip is drawn (debug id `menu-bar` present in the frame); `escape` → strip gone, still in zen.
- [ ] **Step 2:** Run `cargo test -p en-app --test menu_bar`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): menu bar in the title bar`.

## Part B — search, minibuffer, minibuffer commands (Tasks 8a-14)

Part B builds on part A's registry, `run_command`, `message`/`echo`, theme preview/restore, `fields`/`set_setting` and
the `TabContent` enum. New crate `crates/en-search` (no GPUI; deps `nucleo-matcher =0.3.1`, `serde`, `serde_json`;
dev-deps `org-fixtures` and the workspace's tempdir crate), added to the workspace `members` with `publish = false`.

**Part B decisions** (*my call* unless the design says otherwise):
- **Matcher: `nucleo-matcher` 0.3.1** for the literal (`AtomKind::Substring`) and flex (`AtomKind::Fuzzy`) styles and their
  scores, plus en-search's own code for orderless's prefixes, initialism, `^`/`$` anchors and `%` folding of `ß`-like
  characters (one char → several). nucleo is used through `nucleo_matcher::{Matcher, Config, Utf32Str}` and
  `nucleo_matcher::pattern::{Atom, AtomKind, CaseMatching, Normalization}`; Task 9 Step 0 checks each name against
  the 0.3.1 source in `~/.cargo/registry/src/*/nucleo-matcher-0.3.1/` before writing code. nucleo returns **char
  indices** into its `Utf32Str`; every mark en-search returns is a **byte range** into the candidate's own `&str`.
- **Text search layout for scale** (ezwrite's per-token `String`s would not meet 50 ms on 20 MB / ~3 M words): each
  document keeps its text, a sorted, de-duplicated vocabulary of folded words (`Vec<Box<str>>`), and one
  `Tok { start: u32, end: u32, rank: u32, sent: u32 }` per word (rank = index in the vocabulary). A query word's
  matches in a document are the contiguous rank range `lo..hi` of vocabulary entries that start with it
  (`partition_point`), whole-word when `vocab[lo] == word`; a document where any query word has an empty range is
  skipped without touching its tokens. Units hold `Range<u32>` into the token array.
- **Corpus snapshots:** `Corpus` is `Clone` and cheap to clone (documents are `Arc`); the Workspace holds
  `Arc<Corpus>`, queries take a clone of the `Arc` to a background thread, an update makes a new `Corpus` with one
  document replaced (`Arc::make_mut`).
- **History:** one file `minibuffer-history.json` in the app data folder (written only through `AppData::write`,
  so `app_data.rs` stays the only writer); one `History` per prompt key; recently opened files are the history key
  `"file"` in the same file (the store for `C-x b`'s "Recent files").
- **Minibuffer state is pure** (`en_search::completion`), the view (`en-app/src/minibuffer.rs`) only draws it and
  feeds it keys, so vertico's behaviour is pinned by plain tests.
- **Reverse layout keys:** with the list above the prompt (the default), `up`/`C-p` move visually up, i.e. to the
  next-worse candidate, as vertico-reverse remaps them; `down`/`C-n` move toward the prompt.
- **gpui 0.9 gaps and their workarounds** (each is pinned by a test in the task that meets it):
  1. `InputState::set_value` turns event emission off, so it emits no `InputEvent::Change`: every place that sets the
     prompt's text (Tab insert, `M-p`/`M-n`, directory Backspace, narrowing) calls the refresh itself.
  2. gpui-component's `Input` binds `ctrl-x` (cut) in context `Input`, which would win over the Workspace's `ctrl-x b`
     / `ctrl-x ctrl-f` while the prompt has focus (recursive minibuffers). Part B adds an Emacs-preset row
     `ctrl-x` → GPUI's `NoAction` in `Minibuffer > Input` and `SearchOverlay > Input` (Task 12b-1), so the prefix reaches
     the Workspace; the Windows and macOS presets keep Ctrl+X as cut.
  3. A key that must fall through to `Input`'s own handling when it does not apply (Backspace) is a registry row whose
     handler calls `cx.propagate()`; Task 12b-2's test proves the fallthrough (GPUI moves on to the next matched
     binding, which is Input's own `backspace`). A `capture_key_down` fallback would not fire, because Input's
     `backspace` binding handles the key first (architect minor 3); if a fallback is ever needed, use the Workspace's
     keystroke interceptor.
  4. `ScrollHandle::bounds_for_item` exists (gpui-pre `elements/div.rs`); `UniformListScrollHandle::scroll_to_item`
     with `ScrollStrategy::{Top, Center, Nearest}`; `StyledText::with_highlights(Vec<(Range<usize>, HighlightStyle)>)`;
     `cx.background_spawn`; `cx.background_executor().timer(Duration)`; `cx.write_to_clipboard(ClipboardItem::new_string(..))`.
- **Spec change recorded:** the design's `M-s l` / `M-s o` are `M-g l` / `M-g o` (the user's `M-s` is save).
- **Spec change recorded (architect minor 9):** the design (§2 Live preview) says a file candidate opens in a preview
  tab. Plan 3 gives `find-file` and `switch-buffer` no preview (they show the annotation only); the preview hooks
  cover themes, consult-line and consult-outline, and the overlay's own preview pane.

### Task 8a: en-search — Org text units, folding, the corpus and `query`

**Files:**
- Create: `crates/en-search/{Cargo.toml, src/lib.rs, src/fold.rs, src/text.rs, tests/text.rs}`
- Modify: workspace `Cargo.toml` (member), `CLAUDE.md` (one line: `en-search` has no GPUI)

**Interfaces:**
- Consumes: ezwrite `ezw-core/src/search.rs` (tokenizer, `fold_into`, sentences, `find_in`, `pick`, excerpt), ported.
- Produces:
  ```rust
  // en_search::fold
  pub fn fold_into(out: &mut String, c: char);            // ezwrite's table: lower-case, accents dropped, ß→ss, æ→ae, œ→oe, þ→th
  pub fn fold(s: &str) -> String;
  pub fn fold_with_map(s: &str) -> (String, Vec<usize>);  // map[i] = byte offset in s of the char that made folded byte i; map.len() == folded.len() + 1, last = s.len()
  // en_search::text
  #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)] pub enum Tier { PhraseInHeading, Phrase, Sentence, Paragraph }
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct Hit { pub rel: PathBuf, pub title: String, pub heading: Option<usize> /* byte offset of the heading line above */,
                   pub tier: Tier, pub words: Vec<Range<usize>>, pub paragraph: Range<usize>, pub excerpt: String, pub excerpt_marks: Vec<Range<usize>> }
  pub const LIMIT: usize = 60; pub const WINDOW_CHARS: usize = 90; pub const BEFORE_CHARS: usize = 30;
  #[derive(Debug, Clone, Default)] pub struct Corpus { /* BTreeMap<PathBuf, Arc<Doc>> */ }
  impl Corpus {
      pub fn new() -> Corpus;
      pub fn set_file(&mut self, rel: &Path, title: &str, text: String);   // adds or replaces; a text ≥ u32::MAX bytes is skipped
      pub fn remove_file(&mut self, rel: &Path) -> bool;
      pub fn len(&self) -> usize;  pub fn bytes(&self) -> usize;  pub fn text(&self, rel: &Path) -> Option<&str>;
  }
  pub fn units(text: &str) -> Vec<(Range<usize>, bool /* heading */)>;
  pub fn query(c: &Corpus, q: &str, limit: usize) -> Vec<Hit>;   // sorted (tier, prefixes, rel path, unit order)
  ```
- **Units (Org rules)**, line by line (`\n` or `\r\n`; offsets are into the text as given, a BOM included; the first line starts after a BOM):
  - a heading line (`*`… at column 0 followed by a space, a tab or the line end) is one unit, `heading = true`, its range
    from after the stars and the one space to the line end (keyword, priority and tags stay in it);
  - a blank line ends a paragraph; other lines join the open paragraph;
  - skipped (they end the open paragraph and make no unit), after leading spaces/tabs: lines starting `#+` (keywords,
    block delimiters; block contents are text), `#` alone or `# ` (comments), `SCHEDULED:`, `DEADLINE:`, `CLOSED:`;
    a drawer: a line that trims to `:NAME:` (`[A-Za-z0-9_-]+`, not `END`) up to and including the next line that trims
    to `:END:` (any case); with no `:END:` before the next heading or the end, only the `:NAME:` line is skipped;
  - the title is a unit of its own (range `0..0`, heading) only when the text has no heading unit (ezwrite's rule).
  - `heading` of a hit is the line start of the last heading line at or before the unit (`None` before the first).
- Port the tokenizer, sentence numbering, tiering (`find_in`/`pick`) and `excerpt` from ezwrite as they are, on the
  layout in "Part B decisions" (vocabulary ranks).

- [ ] **Step 1: Write the failing tests** (`tests/text.rs`):
  - `words_in_any_order_same_paragraph`: `set_file("a.org","A","* A\n\nThe rain fell hard on the old roof.\n")`;
    `query(&c,"roof rain",10)` has one hit: `rel "a.org"`, `tier Sentence`, `words [9..13, 35..39]`, `paragraph 5..40`,
    `heading Some(0)`, `excerpt "The rain fell hard on the old roof."`, `excerpt_marks [4..8, 30..34]`.
  - `tiers_rank_heading_phrase_first`: text `"* Old roof\nThe old roof leaks.\n\nOld paint and a roof.\n\nOld paint. A roof.\n"`;
    `query("old roof")` tiers are `[PhraseInHeading, Phrase, Sentence, Paragraph]`.
  - `prefix_and_folding`: text `"Café über Straße\n"`: `"cafe ube"`, `"strasse"`, `"CAFÉ"` each give one hit; `"cafes"` none.
  - `org_lines_skipped`: text `"#+title: Roof\n* H\n:PROPERTIES:\n:ID: roof\n:END:\nSCHEDULED: <2026-11-18 Wed>\n#+begin_src\nroof code\n#+end_src\n# roof comment\nbody\n"`:
    `query("roof")` is exactly one hit whose excerpt is `"roof code"`; `query("wed")` is empty;
    `units(text)` is `[(16..17,true),(87..96,false),(122..126,false)]` (slices `"H"`, `"roof code"`, `"body"`).
  - `unterminated_drawer_is_text`: `"* H\n:NOTES:\nroof\n* I\n"` → one hit for `"roof"`.
  - `heading_unit_keeps_keyword_and_tags`: `units("** TODO Fix roof :home:\n") == [(3..23, true)]`; `query("todo fix")`
    is `PhraseInHeading` with `heading Some(0)`.
  - `crlf_and_bom_offsets`: `"\u{feff}* A\r\nroof here\r\n"`: the hit's `words == [8..12]`, `paragraph == 8..17`.
  - `title_unit_when_no_heading`: `set_file("n.org","Roof notes","plain text\n")`; `query("notes")` → one hit,
    `PhraseInHeading`, `words` empty, `excerpt "Roof notes"`, `excerpt_marks [5..10]`.
  - `replace_and_remove`: a.org `"roof\n"` → 1 hit; `set_file(a,"none\n")` → 0; b.org `"roof\n"` → 1; `remove_file(b)` is
    `true` → 0; again `false`; `len()` is 1.
  - `path_order_and_limit`: b.org and a.org both `"roof\n"` → hit rels `["a.org","b.org"]`; limit 1 → 1 hit; queries
    `["", "   ", "***", "ß", "\u{0}", "日本語", "😀 roof", "’", "a\u{301}"]` do not panic.
  - `excerpt_cuts_on_words`: one paragraph `w0 … w39 roof w40 … w79` (single spaces): the excerpt starts and ends with
    `"…"`, has at most `WINDOW_CHARS + 2` chars, and its one mark slices to `"roof"`.
  - `fold_map`: `fold_with_map("Straße")` is `("strasse", [0,1,2,3,4,4,6,7])`.
- [ ] **Step 2:** Run `cargo test -p en-search`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(search): en-search text search over Org units`.

### Task 8b: corpus from the index, its lifecycle, budget, `en-cli bench-search`

**Files:**
- Create: `crates/en-search/src/load.rs`, `crates/en-search/tests/budget.rs`, `crates/en-cli/src/bench_search.rs`,
  `crates/en-app/tests/corpus.rs`
- Modify: `crates/en-search/src/lib.rs`, `crates/en-cli/src/{lib.rs, main.rs}`, `crates/en-cli/tests/` (one test),
  `crates/en-app/src/workspace.rs`, `crates/en-app/Cargo.toml`, `crates/en-cli/Cargo.toml`

**Interfaces:**
- Consumes: Task 8a; `org_index::Index` (its `FileEntry { rel_path, title, .. }` list), `org_fixtures::journal`;
  the Workspace's `index_gen` ticket, `index_done`, `open_folder_at`, and the function the watcher's file events
  reach (plan 2 Task 9a).
- Produces:
  ```rust
  // en_search::load
  pub fn read_text(path: &Path) -> io::Result<String>;  // exactly as en_app::open::read_document: from_utf8, else from_utf8_lossy; a BOM is kept
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct LoadStats { pub files: usize, pub bytes: usize, pub failed: usize, pub ms: u64 }
  pub fn build(root: &Path, files: &[(PathBuf /* rel */, String /* title or file stem */)]) -> (Corpus, LoadStats);
  // en_app::Workspace
  pub fn corpus(&self) -> Option<&Arc<Corpus>>;
  pub fn corpus_status(&self) -> &str;   // "" | "Reading files for search…" | "Search: N files"
  ```
  - After `index_done` with the current ticket, the Workspace spawns `build` on `cx.background_spawn` with the index's
    file list; the result is stored only if `index_gen` still equals the ticket (a root switch drops it). While it
    runs `corpus()` is the old corpus (or `None`); `open_folder_at` clears it.
  - A watcher event for `rel` re-reads that file on the background executor and then sets it (`Arc::make_mut(..).set_file`)
    or removes it when the file is gone or no longer indexed.
  - `en-cli bench-search ROOT QUERY…` (no cache; reads the index with `cache_dir: None`) prints
    `corpus N files N.N MB in N ms`, then `resident ~N MB` (approximate: `Corpus::bytes()` plus token count × 16, the
    `Tok` size; the user's 17.8 MB corpus should cost about 70 MB, architect minor 7), then one line per query
    `"<q>": N hits, median N.N ms of 9`; exit 0.

- [ ] **Step 1: Write the failing tests:**
  - `tests/text.rs` `read_text_matches_open`: a tempdir file with a BOM and one with invalid UTF-8 (writes marked
    `// gate: allowed`): `read_text` equals `String::from_utf8_lossy(bytes)` for both and keeps the BOM.
  - `tests/budget.rs` (`#[ignore]`, release only: `assert!` bounds apply when `!cfg!(debug_assertions)`):
    - `text_query_budget_20mb`: 1,500 files `journal(13_400, i)` named `f{i}.org` → `bytes() >= 20_000_000`; take
      `common` = the most frequent folded word of `f0.org` and `rare` = a 4-letter prefix of a word that occurs once in
      `f1.org`; after one warm-up query, the median of 9 runs of `query(&c, "<common> <rare>", LIMIT)` and of
      `query(&c, "<common> <common2>", LIMIT)` (two most frequent) are each `< 50 ms`; both return hits.
    - `corpus_build_budget`: the 1,500 `set_file` calls take `< 3 s`.
  - `crates/en-cli/tests/` `bench_search_prints_lines`: on a `gen-fixtures` dir, output matches
    `^corpus \d+ files \d+\.\d MB in \d+ ms$`, `^resident ~\d+ MB$` and `^"roof": \d+ hits, median \d+\.\d ms of 9$`.
  - `crates/en-app/tests/corpus.rs` (headless, tempdir root with `a.org "* A\nroof\n"`, `b.org "* B\n"`, `c.org "x\n"`):
    - `corpus_builds_after_index`: after `run_until_parked`, `corpus().unwrap().len() == 3`, `corpus_status() == "Search: 3 files"`.
    - `root_switch_rebuilds`: `open_folder_at(other)` where other holds one file → the corpus has 1 file and no
      `a.org`; a build result from the old ticket (call the Workspace's corpus-done entry with the old ticket) is ignored.
    - `watcher_update_replaces`: rewrite `a.org` to `"* A\nslate\n"` and feed the watcher entry for `a.org` →
      `query(corpus,"slate",10)` has 1 hit and `"roof"` none; delete `b.org` and feed it → `len() == 2`.
- [ ] **Step 2:** Run `cargo test -p en-search -p en-cli -p en-app --test corpus`. Expected: FAIL.
- [ ] **Step 3:** Implement. If the budget misses, profile before changing the layout; splitting documents across
  `std::thread::scope` workers (`available_parallelism`) is allowed and keeps results in the same order.
- [ ] **Step 4:** Run `tools/gate.sh`, then `cargo test --release -p en-search -- --ignored`. Expected: `gate: passed`, both pass.
- [ ] **Step 5:** Commit `feat(search): corpus built from the index on a background thread, 20 MB budget`.

### Task 9: en-search — the orderless matcher

**Files:**
- Create: `crates/en-search/src/orderless.rs`, `crates/en-search/tests/orderless.rs`, `crates/en-app/licenses/nucleo-matcher-MPL-2.0.txt`
  (the crate's `LICENSE` file, verbatim, preceded by the line `nucleo-matcher (https://github.com/helix-editor/nucleo) is used under the MPL-2.0.` and a blank line)
- Modify: `crates/en-search/{Cargo.toml, src/lib.rs}`, `tools/run-windows.sh` only if it copies single licence files

**Interfaces:**
- Consumes: Task 8a's `fold_with_map`; nucleo-matcher 0.3.1.
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Kind { Any, Literal, Start, End, Flex }
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct Component { pub needle: String, pub kind: Kind, pub exclude: bool, pub fold: bool, pub case_sensitive: bool }
  #[derive(Debug, Clone, PartialEq, Eq, Default)] pub struct Pattern { pub components: Vec<Component> }
  impl Pattern { pub fn parse(input: &str) -> Pattern; pub fn is_empty(&self) -> bool; }
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct Mark { pub range: Range<usize> /* bytes */, pub component: u8 /* index % 4 */ }
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct Match { pub index: u32, pub score: u32, pub marks: Vec<Mark> }
  pub struct Matcher { /* nucleo Matcher + buffers; not Send-shared, one per thread */ }
  impl Matcher { pub fn new() -> Matcher; pub fn matches(&mut self, p: &Pattern, text: &str) -> Option<(u32, Vec<Mark>)>; }
  pub fn filter(p: &Pattern, texts: &[&str]) -> Vec<Match>;   // candidate order; empty pattern → all, score 0, no marks
  pub const STYLE_SCORE: [u32; 4] = [400_000, 300_000, 200_000, 100_000];  // above any nucleo u16 score  // literal, prefixes, initialism, flex
  ```
- **Parse:** split on runs of spaces; per component, leading dispatchers (any order, each once): `!` exclude, `=`
  literal, `^` start, `~` flex, `%` fold; a trailing `$` makes it `End`. A component that is only dispatchers is
  dropped. `case_sensitive` = the needle has an upper-case char (smart case, per component).
- **Match** (all components must hold, in any order):
  - `Any`: the first style that matches, in order: literal (substring; nucleo `Substring`), prefixes (the needle split at
    `-`; each part is a prefix of successive words, words split at non-alphanumerics, in order, not necessarily
    adjacent), initialism (each needle char starts a successive word, in order), flex (nucleo `Fuzzy`).
    Score = `STYLE_SCORE[style] + nucleo's score` (0 for prefixes and initialism).
  - `Literal` only literal; `Flex` only flex; `Start` the text starts with the needle; `End` it ends with it.
  - `exclude`: the component holds when the text does **not** match it literally; it adds no marks.
  - `fold` (`%`): nucleo with `Normalization::Smart`, and for our own styles both sides through `fold_with_map`, mapping
    marks back to byte ranges of the text. Without `%`: `Normalization::Never`.
  - `score` of a match = the sum over components; marks sorted by start, adjacent marks of one component merged.
- [ ] **Step 0:** Check every nucleo name above in the 0.3.1 source; adjust the calls (not the semantics) if a name differs.
- [ ] **Step 1: Write the failing tests** (`tests/orderless.rs`; `m(p, t)` = `Matcher::new().matches(&Pattern::parse(p), t)`):
  - `parse_dispatchers`: `parse("foo !bar =baz ^qu ux$ ~fz %cafe !")` has 7 components with kinds
    `[Any, Any, Literal, Start, End, Flex, Any]`, needles `["foo","bar","baz","qu","ux","fz","cafe"]`, `exclude` only on
    the second, `fold` only on the last.
  - `components_in_any_order`: `m("narrow sub","narrow-to-subtree")` and `m("sub narrow",…)` are `Some`; `m("narrow xyz",…)` is `None`.
  - `styles`: on `"narrow-to-subtree"`: `"row"` marks `[3..6]`; `"na-to-su"` marks `[0..2, 7..9, 10..12]`;
    `"nts"` marks `[0..1, 7..8, 10..11]`; `"nrwsbt"` is `Some`.
  - `exclusion`: `m("!sub","narrow-to-subtree")` is `None`; `m("!sub","widen")` is `Some` with no marks.
  - `anchors`: `"^nar"` `Some`, `"^sub"` `None`, `"tree$"` `Some`, `"row$"` `None` (all on `"narrow-to-subtree"`).
  - `smart_case`: `m("Narrow","narrow-to-subtree")` `None`; `m("narrow","Narrow")` `Some`.
  - `fold_only_with_percent`: `m("cafe","Café")` `None`; `m("%cafe","Café")` marks `[0..5]`; `m("%strasse","Straße")` marks `[0..7]`.
  - `marks_carry_component`: `m("sub nar","narrow-to-subtree")` marks `[{0..3, 1}, {10..13, 0}]`.
  - `scores_order_styles`: `filter(parse("nts"), ["nxtxs","new-tab-set","ants"])` sorted by score desc gives texts
    `["ants","new-tab-set","nxtxs"]`.
  - `empty_pattern_keeps_all`: `filter(parse("  "), 3 texts)` → 3 matches, indices 0,1,2, no marks.
  - `budget_100k_candidates` (`#[ignore]`, bound only in release): 100,000 texts `"Projects / Area {i % 97} / Meeting notes {i} about roof {i % 13}"`;
    the median of 9 `filter` runs of `"roof meet"`, of `"r"` and of `"pamn"` are each `< 50 ms`.
- [ ] **Step 2:** Run `cargo test -p en-search --test orderless`. Expected: FAIL.
- [ ] **Step 3:** Implement. If the budget misses, chunk `texts` over `std::thread::scope` workers, one `Matcher` each.
- [ ] **Step 4:** Run `tools/gate.sh` and `cargo test --release -p en-search -- --ignored`. Expected: `gate: passed`, pass.
- [ ] **Step 5:** Commit `feat(search): orderless matcher with dispatchers and per-component marks`.

### Task 10: en-search — sorting, history and frecency; history saved in app data

**Files:**
- Create: `crates/en-search/src/sort.rs`, `crates/en-search/tests/sort.rs`, `crates/en-app/tests/history.rs`
- Modify: `crates/en-search/src/lib.rs`, `crates/en-app/src/{app_data.rs, workspace.rs}`

**Interfaces:**
- Consumes: Task 9's `Match`; `AppData::{read, write}`; `Workspace::open_file`'s success path (`opened`).
- Produces:
  ```rust
  pub const RECENT_CAP: usize = 100; pub const RECENT_FIRST: usize = 5; pub const FREQ_CAP: usize = 500; pub const PROMPTS_CAP: usize = 50;
  #[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
  pub struct History { pub recent: Vec<String> /* most recent first */, pub freq: BTreeMap<String, u32> }
  impl History { pub fn record(&mut self, s: &str); }
  #[derive(Debug, Clone, PartialEq, Eq, Default)] pub struct Histories { pub prompts: BTreeMap<String, History> }
  impl Histories { pub fn get(&self, key: &str) -> Option<&History>; pub fn record(&mut self, key: &str, s: &str);
                   pub fn to_json(&self) -> String; pub fn from_json(s: &str) -> Histories; }
  #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum SortMode { History, Score, Keep }
  pub fn sort(matches: &mut Vec<Match>, texts: &[&str], h: Option<&History>, mode: SortMode);
  // en_app
  pub const app_data::HISTORY_FILE: &str = "minibuffer-history.json";
  impl Workspace { pub fn histories(&self) -> &Histories; pub fn record_choice(&mut self, key: &str, text: &str); }
  ```
  - `record(s)`: every `freq` value (`s`'s included) becomes `v * 9 / 10` (integer), zeros dropped; then `freq[s] += 100`; `s` moves to
    the front of `recent` (no duplicates), `recent` truncated to `RECENT_CAP`; `freq` past `FREQ_CAP` drops its smallest
    values (ties: the later key in `BTreeMap` order first).
  - `SortMode::History` (vertico's history sort with prescient's frequency): first candidates in `recent[..RECENT_FIRST]`
    by that order; then those with a `freq` value, by value descending; then by text length, then by text. `Score`:
    score descending, then length, then `index`. `Keep`: `index` order.
  - JSON: `{"version":1,"prompts":{"<key>":{"recent":[…],"freq":{…}}}}`; anything else (bad JSON, another version)
    reads as empty; caps are applied on load; at most `PROMPTS_CAP` prompts (the ones with the most `recent` entries kept).
  - `record_choice` records and saves the file through `AppData::write` (an error goes to `message`); the Workspace
    loads it at build. Each file opened into a tab is recorded under key `"file"` as its full path.
- [ ] **Step 1: Write the failing tests** (`tests/sort.rs`, plain):
  - `record_moves_to_front_and_caps`: record `a`,`b`,`a` → `recent ["a","b"]`; 150 distinct records → `recent.len() == 100`.
  - `frequency_decays`: record `a` three times, then `b` → `freq == {a: 243, b: 100}`.
  - `history_sort_recent_then_freq_then_length`: record `alpha` ×3, then `r1`…`r5`; candidates
    `["zeta","alpha","r1","r5","be"]` → `["r5","r1","alpha","be","zeta"]`.
  - `history_sort_without_history`: `["zeta","alpha","be","gamma"]`, `None` → `["be","zeta","alpha","gamma"]`.
  - `score_sort`: scores `[5,9,9]`, texts `["aa","bbb","b"]` → indices `[2,1,0]`. `keep_sort`: indices unchanged.
  - `json_round_trip_and_bad_input`: a `Histories` with two keys survives `to_json`/`from_json`; `from_json("nope")`,
    `from_json("{\"version\":2}")` are empty; a file whose `recent` has 300 entries loads with 100.
  - Headless `tests/history.rs`:
    - `record_choice_saves`: `record_choice("M-x","widen")` → the data dir's `minibuffer-history.json` parses with
      `prompts["M-x"].recent == ["widen"]`; a new Workspace on the same data dir has the same `histories()`.
    - `opened_files_are_recent`: open `a.org` then `b.org` → `histories().get("file").recent` is `[<root>/b.org, <root>/a.org]`.
- [ ] **Step 2:** Run `cargo test -p en-search --test sort` and `cargo test -p en-app --test history`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(search): history and frecency sorting, saved in app data`.

### Task 11a: Telescope overlay — view, Text source, debounce and stale results

**Files:**
- Create: `crates/en-app/src/search_ui.rs` (pure), `crates/en-app/src/search_overlay.rs` (view),
  `crates/en-app/tests/{search_ui.rs, search_overlay.rs}`
- Modify: `crates/en-app/src/{workspace.rs, commands.rs, lib.rs}`

**Interfaces:**
- Consumes: Tasks 8b (`corpus()`), 9-10; part A's `search::*` actions and `SearchOverlay > Input` rows, `run_command`,
  `key_label`; the index's `HeadingEntry.olpath` (a hit's `heading` offset → the entry with that `offset`);
  ezwrite's `ezw-desktop/src/{search_ui.rs, overlays/search.rs, overlays/mod.rs}` (layout, `step`, `upper_third_offset`,
  fade), ported.
- Produces:
  ```rust
  // en_app::search_ui (pure)
  #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum SearchSource { Text, Headings, Files, Tabs }
  impl SearchSource { pub const ALL: [SearchSource; 4]; pub fn label(self) -> &'static str /* "Text" "Headings" "Files" "Tabs" */;
                      pub fn next(self) -> SearchSource; pub fn prev(self) -> SearchSource; pub fn empty_message(self) -> &'static str; }
  pub const ROW_H: f32 = 56.; pub const DEBOUNCE_MS: u64 = 16; pub const FADE_MS: u64 = 140;
  pub fn step(selected: usize, n: usize, by: isize) -> usize;               // wraps; 0 when n == 0
  pub fn upper_third_offset(item_top: f32, container_top: f32, viewport_h: f32, content_h: f32) -> f32;
  pub fn footer(p: Preset) -> String;   // Emacs: "↑↓ or C-n / C-p choose · RET open · TAB source · ESC close" in p's notation, via format_keys; other presets: "↑↓ choose · RET open · TAB source · ESC close"
  #[derive(Debug, Clone, PartialEq, Eq)] pub enum Target { Point { path: PathBuf, offset: usize, marks: Vec<Range<usize>> }, Heading { path: PathBuf, offset: usize }, File(PathBuf), Tab(usize) }
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct ResultRow { pub line1: String, pub line1_marks: Vec<Mark>, pub line2: String, pub target: Target }
  // en_app::search_overlay
  impl SearchOverlay { pub fn source(&self) -> SearchSource; pub fn rows(&self) -> &[ResultRow]; pub fn selected(&self) -> usize;
                       pub fn generation(&self) -> u64; pub fn apply_result(&mut self, gen: u64, rows: Vec<ResultRow>, cx: &mut Context<Self>) -> bool; }
  impl Workspace { pub fn open_search(&mut self, s: SearchSource, window: &mut Window, cx: &mut Context<Self>);
                   pub fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>);
                   pub fn search_overlay(&self) -> Option<&Entity<SearchOverlay>>; }
  ```
  - `search::text`, `search::headings`, `search::files` handlers (replacing part A's placeholders) call `open_search`
    with Text / Headings / Files; this task fills Text only (the other sources show `empty_message`).
  - Text rows: `line1` = the file title, then ` · ` and the outline path of the hit's heading (the `HeadingEntry.olpath`, which already ends with the heading's own
    title) joined `" / "` when it has a heading;
    `line2` = the excerpt with `excerpt_marks` (component 0); target `Point { offset: words[0].start (paragraph.start
    when empty), marks: words }`.
  - Query path: `InputEvent::Change` → a `DEBOUNCE_MS` timer → `generation += 1` → `cx.background_spawn(query(..))`
    on a clone of `corpus()` → `apply_result(gen, rows)`; a result whose `gen` is not the latest is dropped. With no
    corpus yet the list shows `corpus_status()`.
  - Layout as ezwrite's: overlay 80% × 72% of the window, top 9%, results column 46% (uniform list, `ROW_H`), the
    preview to the right (Task 11b), the footer at the bottom; fades in over `FADE_MS`; drawn over everything,
    `occlude()`, colours from `Palette` (`bg_alt` panel, `selection` current row, `muted` line2, marks in `accent`).
  - Keys: part A's `SearchOverlay > Input` rows: `search::next`/`prev` (`step` ±1, wrapping, the list scrolls with
    `ScrollStrategy::Nearest`), `search::open` (Task 11b), `search::close`, `search::next_source`/`prev_source`
    (Task 11c). Closing refocuses what had focus before.

- [ ] **Step 1: Write the failing tests:**
  - `tests/search_ui.rs`: `step(2,3,1) == 0`, `step(0,3,-1) == 2`, `step(0,0,1) == 0`; `SearchSource::Tabs.next() == Text`,
    `Text.prev() == Tabs`; `upper_third_offset(900., 100., 600., 3000.) == 600.` and `upper_third_offset(150., 100., 600., 3000.) == 0.` (ezwrite's formula, clamped); `footer(Emacs)` contains `"C-n / C-p"` and `"ESC"`; `footer(Windows)` contains `"Esc"` and not `"Ctrl+N"` (architect
    minor 2: `ctrl-n`/`ctrl-p` are Emacs-only in the overlay).
  - Headless `tests/search_overlay.rs` (tempdir root: `a.org "* Home\nThe roof leaks.\n"`, `b.org "* Yard\nA roof garden.\n"`, `c.org "x\n"`; corpus ready):
    - `keys_open_text_per_preset`: Emacs `ctrl-\` → `source() == Text`; close; Windows `ctrl-shift-f` → Text.
    - `typing_queries`: type `roof` and park → 2 rows; `rows()[0].line1 == "a · Home"` (title `a` from the stem);
      `line2 == "The roof leaks."`, its mark slices to `"roof"`.
    - `stale_results_dropped`: after a query, `apply_result(generation() - 1, vec![])` returns `false` and rows are unchanged;
      typing `r`,`o`,`o`,`f` with no park between keys and then parking ends with the rows of `"roof"`.
    - `keys_move_and_wrap`: Emacs preset, 2 rows: `down` → 1, `down` → 0, `ctrl-p` → 1, `up` → 0.
    - `close_restores_focus`: the editor had focus; `escape` → `search_overlay()` is `None` and the editor is focused;
      reopen, `ctrl-g` → closed. `echo()` is `None` (Escape in the overlay's Input does not arm Meta).
    - `before_corpus_shows_status`: a Workspace whose corpus is not built yet shows `"Reading files for search…"`.
- [ ] **Step 2:** Run `cargo test -p en-app --test search_ui --test search_overlay`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(search): Telescope overlay with the Text source`.

### Task 11b: overlay preview and open at the match (point jumps, reveal, marks)

**Files:**
- Modify: `crates/en-editor/src/editor.rs`, `crates/en-editor/tests/` (new `reveal.rs`), `crates/en-app/src/{workspace.rs, search_overlay.rs}`,
  `crates/en-app/tests/search_overlay.rs`

**Interfaces:**
- Consumes: Task 11a; `OrgEditor::{set_point, jump_to_heading}` (plan 2; `set_point` clamps to a *visible* point and
  does not unfold); the Workspace's pending `jump: Option<(PathBuf, usize, bool)>` and `take_jump`.
- Produces:
  ```rust
  // en_editor
  impl OrgEditor {
      pub fn reveal_point(&mut self, raw: usize, fraction: f32, cx: &mut Context<Self>); // unfold what hides raw (org-reveal: its heading chain and the entry), set point, scroll its row to `fraction` of the viewport from the top (near the start: as far as it goes)
      pub fn set_marks(&mut self, marks: Vec<Range<usize>>, cx: &mut Context<Self>);     // raw byte ranges painted with the selection colour behind the text; empty clears
      pub fn marks(&self) -> &[Range<usize>];
  }
  // en_app
  #[derive(Debug, Clone, PartialEq, Eq)] pub enum JumpTo { Heading(usize), Point(usize) }
  impl Workspace { pub fn open_at(&mut self, path: &Path, to: JumpTo, window: &mut Window, cx: &mut Context<Self>); }
  impl SearchOverlay { pub fn preview(&self) -> Option<&Entity<OrgEditor>>; pub fn preview_parses(&self) -> usize; }
  ```
  - The pending jump becomes `Option<(PathBuf, JumpTo, bool)>`; `Heading` behaves as today, `Point(o)` calls
    `reveal_point(o, 1.0 / 3.0)`. `open_at` records the visit with the owning heading's offset (as a heading click does).
  - Preview: a read-only `OrgEditor` (not a tab; no history, no fold memory) of the selected row's file, from the
    corpus text, parsed on `background_spawn` (`Document::parse` with the index `Defaults`), kept while the file stays
    the same (`preview_parses` counts parses); for a `Point` target `reveal_point(offset, 1/3)` and `set_marks(marks)`.
    The Workspace's display options (show markup) apply. Placed in the overlay's right column.
  - `search::open`: closes the overlay, then `open_at(path, JumpTo::Point(offset))` for a Text row.

- [ ] **Step 1: Write the failing tests:**
  - en-editor `reveal.rs` (headless): `reveal_point_unfolds`: `"* A\n** B\nroof\n* C\n"` in OVERVIEW; `reveal_point(offset of "roof", 0.)`
    → `point()` is that offset and a drawn row's text is `"roof"`. `reveal_point_a_third_down`: 300 headings `* H{i}\nbody {i}\n`
    SHOW ALL, viewport 600 px: `reveal_point(offset of "body 200", 1/3)` → that row's top is within one row height of 200 px
    from the list top. `marks_paint`: `set_marks(vec![range of "roof"])` → `drawn_quads()` has a quad on that row; `set_marks(vec![])` → none.
  - Headless `tests/search_overlay.rs`:
    - `enter_opens_at_match`: a.org `"* A\n** B\nfirst para\n\nthe roof leaks\n"` with `#+STARTUP: overview` semantics
      (default fold OVERVIEW); search `roof`, `enter` → the overlay is closed, a.org's tab is active, `editor().point()`
      is the offset of `"roof"`, and a drawn row contains `"the roof leaks"`.
    - `bom_crlf_offsets_land`: a file `"\u{feff}* A\r\nthe roof\r\n"` → after `enter` the text at `point()` starts with `"roof"`.
    - `preview_follows_selection`: hits in a.org and b.org: the preview's `path()` is a.org; `down` → b.org and its
      `marks()` are the second hit's words; `up` → a.org; a third hit in a.org reached without leaving a.org keeps `preview_parses()` unchanged.
    - `back_after_search_jump`: after `enter_opens_at_match`, `alt-left` returns to the previous place.
- [ ] **Step 2:** Run `cargo test -p en-editor -p en-app --test search_overlay`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(search): live preview and open at the match`.

### Task 11c: overlay sources Headings, Files and Tabs; Tab cycles the source

**Files:**
- Create: `crates/en-app/src/search_sources.rs`
- Modify: `crates/en-app/src/{search_overlay.rs, workspace.rs}`, `crates/en-app/tests/search_overlay.rs`

**Interfaces:**
- Consumes: Tasks 9-11b; the index's files and headings; the dock's tabs (`TabContent::title`, the editor's path,
  `narrow_bar`); `Histories::get("file")`.
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct Item { pub text: String /* matched */, pub line2: String, pub target: Target }
  pub fn heading_items(index: &Index) -> Vec<Item>;  // text = olpath joined " / " (consult-org-heading; olpath already ends with the title), line2 "file.org · TODO · :a:b:" (parts present only)
  pub fn file_items(index: &Index) -> Vec<Item>;     // text "<title or stem>  <rel path>", line2 the rel path's folder, size and mtime (marginalia)
  pub fn tab_items(ws: &Workspace, cx: &App) -> Vec<Item>; // text the tab title, line2 the path, " · narrowed" when narrowed
  ```
  - Items are built when the index loads or changes (`Arc<Vec<Item>>`; tabs on open); filtering runs
    `orderless::filter` + `sort(.., SortMode::Score)` on `background_spawn` with the same generation counter; with an
    empty query: headings in index order, files by `SortMode::History` with the `"file"` history, tabs in tab order.
  - Rows: `line1` = `text` with the match marks (each component its own colour: `Palette` blue, magenta, green, yellow
    for components 0-3 — orderless's four faces), `line2` muted.
  - Enter: Heading → `open_at(path, JumpTo::Heading(offset))`; File → `open_file`; Tab → activate it. Preview: heading
    → `reveal_point(offset, 1/3)`; file → its start; tab → the file at the tab's point.
  - `search::next_source` / `prev_source` (Tab / Shift+Tab) switch the source and keep the query.

- [ ] **Step 1: Write the failing tests** (headless; root: `p.org "* Projects\n** TODO Roof :home:\n*** Gutter\n"`, `notes/roof.org "#+title: Roof notes\nx\n"`, `z.org "* Z\n"`):
  - `tab_cycles_sources`: open Text, type `ro`; `tab` → Headings, `tab` → Files, `tab` → Tabs, `tab` → Text; `shift-tab` → Tabs; the input still says `"ro"`.
  - `headings_with_annotations`: `alt-r`, type `proj roof` → 1 row; `line1 == "Projects / Roof"`; `line2 == "p.org · TODO · :home:"`.
  - `files_by_title_and_path`: `ctrl-c s`, type `notes roof` → the first row's target is `File(<root>/notes/roof.org)`; type `roof notes` → the same.
  - `enter_on_heading_jumps`: Headings, type `gutter`, `enter` → p.org is active and `point()` is the line start of `*** Gutter`.
  - `windows_keys_open_sources`: Windows preset: `ctrl-t` → Headings, `ctrl-p` → Files; macOS `cmd-t` → Headings.
  - `tabs_source_lists_open_tabs`: open p.org and z.org; Tabs source with no query → 2 rows in tab order; type `z`, `enter` → z.org active.
  - `component_colours`: Headings, type `roof proj` → `line1_marks` has component 0 on `"Roof"` and 1 on `"Proj"`.
- [ ] **Step 2:** Run `cargo test -p en-app --test search_overlay`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(search): headings, files and tabs sources in the overlay`.

### Task 12a: en-search — the completion state machine (vertico, pure)

**Files:**
- Create: `crates/en-search/src/completion.rs`, `crates/en-search/tests/completion.rs`
- Modify: `crates/en-search/src/lib.rs`

**Interfaces:**
- Consumes: Tasks 9-10.
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct Cand { pub text: String, pub group: u16 }
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct Group { pub name: String, pub narrow: Option<char> }
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct Query { pub gen: u64, pub pattern: String, pub narrowed: Option<u16> }
  #[derive(Debug, Clone, PartialEq, Eq)] pub enum Accept { Cand(u32 /* index into cands */), Input(String), Nothing }
  #[derive(Debug, Clone, PartialEq, Eq)] pub enum Visible { Header(String), Row { m: usize /* index into matches() */, selected: bool } }
  pub const SYNC_MAX: usize = 2_000;   // up to this many candidates the view filters on the UI thread
  pub struct Completion { /* groups, Arc<Vec<Cand>>, history, mode, rows, cycle, require_match, input, narrowed, matches, selected, gen, history walk */ }
  impl Completion {
      pub fn new(groups: Vec<Group>, cands: Arc<Vec<Cand>>, mode: SortMode, history: History, rows: usize, require_match: bool) -> Completion;
      pub fn input(&self) -> &str;
      pub fn set_input(&mut self, s: &str) -> Query;            // narrowing parse; bumps gen
      pub fn run(q: &Query, cands: &[Cand], history: &History, mode: SortMode) -> Vec<Match>; // filter + sort, group order kept (consult): sorted within each group, groups in source order; Send-safe, for background_spawn
      pub fn apply(&mut self, gen: u64, matches: Vec<Match>) -> bool;  // false = stale; selection resets to 0 (or `select`)
      pub fn filter_now(&mut self);                                      // run + apply for the current input
      pub fn matches(&self) -> &[Match];  pub fn selected(&self) -> Option<usize>;  pub fn cands(&self) -> &Arc<Vec<Cand>>;
      pub fn select_cand(&mut self, index: u32);                          // consult-line's start line; kept until the input changes
      pub fn next(&mut self); pub fn prev(&mut self); pub fn page_down(&mut self); pub fn page_up(&mut self); pub fn first(&mut self); pub fn last(&mut self);
      pub fn insert_text(&self) -> Option<String>;      // vertico-insert: the selected candidate's text
      pub fn common_prefix(&self) -> Option<String>;    // of every match's text, when longer than the input
      pub fn accept(&self) -> Accept; pub fn accept_input(&self) -> Accept;
      pub fn history_prev(&mut self) -> Option<String>; pub fn history_next(&mut self) -> Option<String>;
      pub fn count_label(&self) -> String;              // "<selected+1>/<matches>", "0/<n>" when nothing matches
      pub fn narrowed(&self) -> Option<u16>; pub fn widen(&mut self) -> bool; pub fn narrow_keys(&self) -> Vec<(char, String)>;
      pub fn showing_narrow_help(&self) -> bool;        // input is exactly "<"
      pub fn visible(&self, reverse: bool) -> Vec<Visible>;  // at most `rows` candidate rows around the selection, group headers before each group's first visible row
  }
  ```
  - Narrowing (consult): when the input starts with `<key> ` for a group's key, `narrowed` becomes that group, the prefix
    is removed (`input()` no longer has it; the view writes it back with `set_value` and refreshes, see gap 1) and only
    that group's candidates match; `widen` clears it (the view calls it on Backspace in an empty input).
  - Moves wrap (vertico-cycle). Paging moves by `rows`, clamped (no wrap). `accept`: the selected candidate, else
    `Input(input)` unless `require_match` (then `Nothing`).
  - `visible(reverse = true)`: the same rows bottom-up: group blocks in reverse order, each block's header above its
    rows, the rows of a block reversed, so the best candidate sits next to the prompt.
  - History walk (`M-p`/`M-n`): `history_prev` steps into `history.recent` (most recent first), stopping at the oldest;
    `history_next` steps back, ending at the input as it was before the walk.

- [ ] **Step 1: Write the failing tests** (`tests/completion.rs`; `c(texts)` = one unnamed group, empty history, `SortMode::History`, rows 15):
  - `filters_and_counts`: `["narrow-to-subtree","widen","next-line"]`, input `"n"`, `filter_now` → texts
    `["widen","next-line","narrow-to-subtree"]`, `count_label() == "1/3"`; input `"nar"` → 1 match, `"1/1"`; input `"zzz"` →
    `"0/0"`, `accept() == Input("zzz")`; with `require_match` → `Nothing`.
  - `cycle_wraps`: 3 matches: `next` ×3 → 0; `prev` → 2.
  - `paging`: 40 candidates `c00`…`c39`, rows 15: `page_down` → 15, → 30, → 39; `page_up` → 24; `first` → 0; `last` → 39.
  - `insert_and_common_prefix`: `["~/org/notes/","~/org/novel.org","~/org/now.org"]`, input `"~/org/n"` →
    `common_prefix() == Some("~/org/no")`; input `"~/org/no"` → `None`; `insert_text()` is the selected match's text.
  - `narrowing`: groups Tabs `t`, Recent files `r`, Files `f` with one candidate each; `set_input("r ")` → `narrowed() == Some(1)`,
    `input() == ""`, the only match is group 1's; `widen()` → `true`, all 3; `set_input("<")` → `showing_narrow_help()` and
    `narrow_keys() == [('t',"Tabs"),('r',"Recent files"),('f',"Files")]`.
  - `history_walk`: history recent `["b","a"]`, input `"x"`: `history_prev` → `"b"`, → `"a"`, → `"a"`; `history_next` → `"b"`, → `"x"`.
  - `visible_rows_both_layouts`: groups A (`a1`,`a2`) and B (`b1`): `visible(false) == [Header A, Row a1 sel, Row a2, Header B, Row b1]`;
    `visible(true) == [Header B, Row b1, Header A, Row a2, Row a1 sel]`.
  - `window_follows_selection`: 40 candidates, rows 15, `last()` → the visible rows are matches 25..=39.
  - `stale_apply_ignored`: `q1 = set_input("a")`, `q2 = set_input("ab")`: `apply(q1.gen, ..)` is `false`, `apply(q2.gen, ..)` `true`.
  - `select_cand_kept`: 5 candidates, `select_cand(3)` after `filter_now` → `selected()` is the match whose index is 3.
- [ ] **Step 2:** Run `cargo test -p en-search --test completion`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(search): vertico-style completion state`.

### Task 12b-1: the minibuffer view, `completing_read`, list keys, echo area

**Files:**
- Create: `crates/en-app/src/minibuffer.rs`, `crates/en-app/src/completing.rs`, `crates/en-app/tests/minibuffer.rs`
- Modify: `crates/en-app/src/{workspace.rs, commands.rs, settings.rs, settings_page.rs, lib.rs}`,
  `crates/en-ext/src/lib.rs`, `crates/en-ext/tests/keys.rs`, `crates/en-app/tests/settings_page.rs`

**Interfaces:**
- Consumes: Task 12a; Task 10's `histories`/`record_choice`; part A's `mb::*` actions and `Minibuffer > Input` rows,
  `message`/`echo` (the status line's echo drawing moves here), `fields()`/`set_setting`.
- Produces:
  ```rust
  // en_app::completing
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum Payload { None, Command(&'static str), Path(PathBuf), Heading { path: PathBuf, offset: usize }, Tab(usize), Theme(&'static str), Setting(&'static str), Point(usize), Key(String) }
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct Candidate { pub text: String, pub annotation: Option<String>, pub payload: Payload }
  #[derive(Debug, Clone, PartialEq, Eq)] pub struct Source { pub name: &'static str, pub narrow: Option<char>, pub candidates: Vec<Candidate> }
  #[derive(Debug, Clone, PartialEq, Eq)] pub enum Accepted { Candidate(Candidate), Input(String) }
  pub type Hook<A> = Rc<dyn Fn(A, &mut Workspace, &mut Window, &mut Context<Workspace>)>;
  pub struct Request {
      pub prompt: String,                 // "M-x ", "Find file: "
      pub history: &'static str,          // history key
      pub sources: Vec<Source>,           // one group per source; a single source shows no header
      pub initial: String,
      pub sort: SortMode,
      pub require_match: bool,
      pub select: Option<usize>,          // candidate index across sources to start on
      pub refresh: Option<Rc<dyn Fn(&str) -> Option<Vec<Source>>>>,  // new sources for an input (find-file's directory); None = keep
      pub preview: Option<Hook<Option<Candidate>>>,   // Task 12c-1
      pub restore: Option<Hook<()>>,                   // Task 12c-1
      pub accept: Hook<Accepted>,
  }
  impl Request { pub fn new(prompt: &str, history: &'static str, sources: Vec<Source>, accept: Hook<Accepted>) -> Request; } // the rest: "", History, true, None…
  // en_app::Workspace
  pub fn completing_read(&mut self, req: Request, window: &mut Window, cx: &mut Context<Self>);
  pub fn minibuffer(&self) -> Option<&Entity<Minibuffer>>;   // the innermost
  pub fn minibuffer_depth(&self) -> usize;   // 0 or 1 here; Task 12b-2 makes it a stack
  // en_app::Minibuffer (test accessors)
  pub fn prompt_line(&self) -> String;        // the count label, a space, the prompt ("[2] " when depth > 1 comes with Task 12b-2)
  pub fn input_text(&self, cx: &App) -> String;
  pub fn drawn_rows(&self) -> Vec<MbRow>;     // top to bottom as drawn
  #[derive(Debug, Clone, PartialEq, Eq)] pub enum MbRow { Header(String), Cand { text: String, annotation: Option<String>, selected: bool, marks: Vec<Mark> } }
  ```
  - **Layout:** docked under the dock, full width, `bg_alt`. Idle (no minibuffer): one line, the echo text (debug id
    `echo-area`). Active: the prompt line (`prompt_line`, then the gpui-component `Input`, no border) and above it
    (setting `minibuffer_reverse`, default `true`) or below it the rows from `Completion::visible`: candidate text with
    marks coloured per component (Task 11c's four colours), the annotation right-aligned in `muted`, the selected row
    on `selection`, group headers in `muted` bold. Height = the rows shown (at most `minibuffer_rows`, default 15;
    it shrinks with fewer matches, like `resize-mini-windows`). Only the visible window is drawn, so 100k candidates
    cost no more than 15 (the virtualised list).
  - **Filtering:** on `InputEvent::Change`, and after every own `set_value` (gap 1): `set_input`; with at most
    `SYNC_MAX` candidates `filter_now`, else `Completion::run` on `background_spawn` and `apply(gen, ..)`. When
    `refresh` returns new sources, the `Completion` is rebuilt with them and the input kept.
  - **Keys** (part A's rows): `mb::next`/`prev` (swapped when reverse, see Part B decisions), `page_down`/`page_up`,
    `first`/`last`, `accept` (Enter), `accept_input` (M-RET), `quit` (Escape, C-g: `restore` hook, pop, nothing else).
    Accepting records the chosen text under the request's history key (`record_choice`), pops the minibuffer, refocuses
    what had focus at open, then runs `accept`. `mb::insert`, `history_prev`/`history_next` come in Task 12b-2.
    Escape-as-Meta never arms in the minibuffer (its Input is on the path).
  - **New registry rows** (en-ext, `in_mx: false`, declared in `commands.rs`): `mb::backspace` `backspace`
    (`Minibuffer > Input`, every preset; this task's handler only calls `cx.propagate()` so Input deletes a character;
    Task 12b-2 adds the narrowed-and-empty case, gap 3); Emacs only: `ctrl-x` → `NoAction` (command `"zed::NoAction"`)
    in `Minibuffer > Input` and `SearchOverlay > Input` (gap 2). Task 1's `no_shadowing_in_any_preset` and
    `no_prefix_clash_in_any_preset` stay green (`NoAction` rows are exempt from the prefix check: add that rule to
    `prefix_clashes` and a test row for it).
  - **Settings:** `fields()` gains, after `fade`, `minibuffer_rows` Appearance "Minibuffer rows" Number 5..30 step 1 and
    `minibuffer_reverse` Appearance "Candidates above the prompt" Bool; `fields_cover_the_design` becomes Appearance ×9,
    Keys ×1, Files ×1, Sidebar ×2, Startup ×1.

- [ ] **Step 1: Write the failing tests** (headless `tests/minibuffer.rs`; `req(texts)` = one source of plain candidates,
  an `accept` hook that stores what it got in an `Rc<RefCell<Vec<Accepted>>>`):
  - `echo_when_idle`: `message("Hi")` → the frame has `echo-area` drawing `"Hi"`; `minibuffer()` is `None`.
  - `completing_read_filters_and_accepts`: `["widen","narrow-to-subtree","next-line"]`; type `nar` → candidate rows'
    texts `["narrow-to-subtree"]`, `prompt_line()` starts `"1/1 "`; `enter` → the hook got `Candidate("narrow-to-subtree")`,
    `minibuffer()` is `None`, the editor has focus again, `histories().get(<key>).recent[0] == "narrow-to-subtree"`.
  - `reverse_layout_and_keys`: 3 candidates, reverse (default): the last drawn row is selected and is the best match;
    `up` → the selected row is the second from the bottom; `set_setting("minibuffer_reverse","false")`, reopen: the
    first row is selected; `down` → the second.
  - `rows_setting_limits`: 40 candidates, `set_setting("minibuffer_rows","10")` → 10 candidate rows drawn; `alt->` → the
    selected text is the 40th match.
  - `alt_enter_accepts_input`: type `zz`, `alt-enter` → `Input("zz")`.
  - `quit_keys`: `ctrl-g` → closed, the hook got nothing, `echo()` is `None`; reopen, `escape` → closed and `echo()` is `None`.
  - `big_candidate_set_off_thread`: 50,000 candidates; type `c4999` → after parking, the first row is `c4999` and the
    frame draws at most `minibuffer_rows` candidate rows.
  - en-ext `keys.rs`: `prefix_clashes` ignores a `NoAction` row (`ctrl-x` NoAction and `ctrl-x b` in one path → empty).
  - `tests/settings_page.rs` `fields_cover_the_design` now expects Appearance ×9, Keys ×1, Files ×1, Sidebar ×2, Startup ×1.
- [ ] **Step 2:** Run `cargo test -p en-ext -p en-app --test minibuffer --test settings_page`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(minibuffer): vertico-style minibuffer view with completing_read`.

### Task 12b-2: Tab insert, history keys, Backspace fallthrough, narrowing, recursion

**Files:**
- Modify: `crates/en-app/src/{minibuffer.rs, workspace.rs, commands.rs}`, `crates/en-app/tests/minibuffer.rs`

**Interfaces:**
- Consumes: Task 12b-1 (`Request`, `Minibuffer`, `completing_read`, the `mb::backspace` row and its `propagate`
  handler, the `NoAction` rows); Task 12a's `Completion::{insert_text, common_prefix, history_prev, history_next, widen}`.
- Produces: `mb::insert`, `mb::history_prev`, `mb::history_next` handlers; `mb::backspace`'s narrowed case;
  `minibuffer_depth()` as a stack; `prompt_line()` prefixed `"[2] "` when depth > 1. No new public types.
  - **Keys:** `insert` (Tab: `common_prefix` when the request has `refresh` (paths), else `insert_text`; then
    `set_value` + refresh, gap 1), `history_prev`/`history_next` (M-p/M-n; each sets the input with `set_value` +
    refresh). `mb::backspace`: handled (`widen`, then refresh) when narrowed with an empty input; otherwise it
    propagates so Input deletes a character (gap 3).
  - **Recursive minibuffers:** `completing_read` while one is open pushes a new one (the outer keeps its state and is
    not drawn); quitting or accepting the inner one returns focus to the outer prompt.

- [ ] **Step 1: Write the failing tests** (`tests/minibuffer.rs`, same helpers as Task 12b-1):
  - `tab_inserts_and_refreshes`: type `nar`, `tab` → `input_text() == "narrow-to-subtree"` and still 1 row (the refresh ran with no Change event).
  - `history_keys`: accept `widen` once; reopen with the same key: `alt-p` → `"widen"`, `alt-n` → `""`.
  - `backspace_falls_through`: type `ab`, `backspace` → `"a"`.
  - `narrow_and_widen`: two sources Tabs `t`, Files `f` (one candidate each): type `t ` → 1 row, the input is empty;
    `backspace` → 2 rows plus 2 headers; type `<` → rows show `t Tabs` and `f Files`.
  - `recursive_minibuffer`: open `req`, then call `completing_read` again from the test with a second request
    (`run_command("mb::execute_command")` is still a placeholder here) → `minibuffer_depth() == 2`,
    `prompt_line()` starts `"[2] "`; `ctrl-g` → 1 and the outer prompt has focus; `ctrl-g` → 0.
  - `ctrl_x_prefix_inside_minibuffer`: Emacs preset, a minibuffer open: `ctrl-x b` → the placeholder message
    `"switch-to-buffer is not available yet"` in `echo()` (it proves the key reached the Workspace; Task 13b makes it depth 2).
    Windows preset: `ctrl-x` in the prompt cuts (select all text first: the input becomes empty).
- [ ] **Step 2:** Run `cargo test -p en-app --test minibuffer`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(minibuffer): Tab insert, history keys, narrowing and recursive minibuffers`.

### Task 12c-1: marginalia, live preview and restore

**Files:**
- Create: `crates/en-app/tests/preview.rs`
- Modify: `crates/en-app/src/{minibuffer.rs, completing.rs, workspace.rs}`

**Interfaces:**
- Consumes: Tasks 12b-1 and 12b-2 (`Request.preview` / `restore` hooks, `Minibuffer`).
- Produces:
  ```rust
  pub const PREVIEW_MS: u64 = 50;   // the selection must rest this long before the preview hook runs
  ```
  - **Marginalia:** annotations come with the candidates (each command task fills them); this task right-aligns them
    and truncates the candidate text first, then the annotation, with `…` when both do not fit.
  - **Preview:** when the selection has rested `PREVIEW_MS` (a timer reset on each move), the request's `preview` hook
    runs with the selected candidate (`None` when nothing matches). `quit` runs `restore` once; `accept` does not run it.

- [ ] **Step 1: Write the failing tests** (headless `tests/preview.rs`):
  - `preview_after_rest_and_restore_once`: a request whose preview hook logs the candidate text and restore counts:
    open, park → log `["a"]`; `down`,`down` quickly then park → log ends with the third text only (one call for the
    two moves); `ctrl-g` → restore count 1; a second request accepted with `enter` → restore count unchanged.
  - `annotation_right_aligned`: a candidate with annotation `"C-x n s  Narrow to the subtree"` → the drawn annotation's
    right edge is within 1 px of the row's content right edge.
- [ ] **Step 2:** Run `cargo test -p en-app --test preview`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(minibuffer): marginalia and live preview with restore`.

### Task 12c-2: embark actions and collect

**Files:**
- Create: `crates/en-app/src/embark.rs`, `crates/en-app/src/collect_view.rs`, `crates/en-app/tests/embark.rs`
- Modify: `crates/en-app/src/{minibuffer.rs, workspace.rs, dock.rs, tab_strip.rs}`

**Interfaces:**
- Consumes: Task 12c-1 (`quit` runs `restore`); Tasks 12b-1 and 12b-2; Task 11b's `open_at`, `JumpTo`; Task 5's
  `TabContent`; the sidebar's reveal (plan 2: a heading click selects its row); `cx.write_to_clipboard`.
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Action { pub key: char, pub label: &'static str, pub id: ActionId }
  #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ActionId { Open, OpenSplit, Narrow, Reveal, CopyPath, CopyId, Describe, Run, CloseTab, Apply }
  pub fn actions(p: &Payload) -> Vec<Action>;
  pub fn run_action(a: ActionId, c: &Candidate, ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) -> Result<(), String>;
  pub enum TabContent { Editor(..), Settings(..), Collect(Entity<CollectView>) }   // the new variant
  impl CollectView { pub fn rows(&self) -> &[Candidate]; pub fn title(&self) -> SharedString; }  // "*Collect: <prompt>*"
  impl Minibuffer { pub fn embark_open(&self) -> bool; pub fn embark_rows(&self) -> Vec<(char, &'static str)>; }
  ```
  - **Embark:** `mb::embark_act` (C-.) shows a popup above the prompt: one line per `actions(payload)` row, `key label`
    (which-key style); the next printable key runs that action (`run_action`), closes the minibuffer (as accept, but
    without recording history) and reports an `Err` through `message`; Escape / C-g closes only the popup.
    Actions: `Command` → `Run` r, `Describe` h; `Path` → `Open` o, `OpenSplit` s, `Reveal` v, `CopyPath` w; `Heading`
    → `Open` o, `OpenSplit` s, `Narrow` n, `Reveal` v, `CopyPath` w, `CopyId` i (only when the heading has an ID);
    `Tab` → `Open` o, `CloseTab` k; `Theme` / `Setting` → `Apply` a. Copying writes the clipboard, never a file.
  - **Collect:** `mb::embark_collect` (C-,) closes the minibuffer (running `restore`) and opens a `Collect` tab holding
    the current matches (text + annotation); a click or Enter on a row runs its first action. The tab is not a file
    (Task 5's rules: `active_path` is `None`, history skips it).

- [ ] **Step 1: Write the failing tests** (headless `tests/embark.rs`):
  - `actions_per_payload`: `actions(&Payload::Command("app::about"))` keys `['r','h']`; a `Heading` without ID has no `i`;
    with ID it does; `Path` → `['o','s','v','w']`.
  - `ctrl_dot_lists_and_runs`: a `Command("app::about")` candidate: `ctrl-.` → `embark_open()`, `embark_rows()` is
    `[('r',"run"),('h',"describe")]`; press `r` → minibuffer closed, `echo()` starts with `"emacsnext "`.
  - `escape_closes_only_the_popup`: `ctrl-.` then `escape` → `embark_open()` false, `minibuffer()` still `Some`.
  - `copy_path_writes_clipboard`: a `Path("/x/a.org")` candidate, `ctrl-.`, `w` → `cx.read_from_clipboard()` text is `"/x/a.org"`.
  - `ctrl_comma_collects`: 3 candidates, type to leave 2, `ctrl-,` → a tab titled `"*Collect: <prompt>*"` is active with 2 rows;
    `active_path()` is `None`; closing it with `ctrl-w` works.
- [ ] **Step 2:** Run `cargo test -p en-app --test embark`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(minibuffer): embark actions and collect`.

### Task 13a: minibuffer commands — M-x, describe-key, describe-command, customize-variable, load-theme

**Files:**
- Create: `crates/en-app/src/mb_commands.rs`, `crates/en-app/tests/mb_commands.rs`
- Modify: `crates/en-app/src/{commands.rs, workspace.rs}`

**Interfaces:**
- Consumes: Tasks 12b-1, 12b-2 and 12c-1 (12c-2's embark actions come with the payloads); `en_ext::{commands, key_label, bindings, format_keys, command}`; part A's
  `run_command`, `fields`, `value_text`, `set_setting`, `doom::themes`, `set_theme`, `preview_theme`, `restore_theme`.
- Produces (each replaces part A's placeholder handler, keeping the id):
  - `mb::execute_command` (`M-x `, history `"M-x"`, `SortMode::History`, require match): every command with `in_mx`
    whose `enabled` rule holds now, text = `name`, annotation = `"<key label>  <description>"` (no key: the
    description), payload `Command(id)`; accept → `run_command(id)` (an `Err` goes to `message`).
  - `mb::describe_command` (`Describe command: `, history `"describe-command"`): the same candidates; accept →
    `message("<name> (<key or "no key">): <description>")`.
  - `mb::describe_key`: `message("Describe key: press a key…")` and arms the Workspace's keystroke interceptor in describe mode: while armed, each keystroke is collected and
    `cx.stop_propagation()` is called, so nothing is matched or dispatched, until they form a full binding of the active preset (or a stroke that no row starts with),
    then `message("<keys in preset notation> runs <name>: <description>")` or `"<keys> is undefined"`, and the
    interceptor disarms.
  - `mb::customize_variable` (`Customize variable: `, history `"customize"`): one candidate per `fields()` entry, text
    = `key`, annotation = `"<value_text>  <label>"`, payload `Setting(key)`; accept → a second `completing_read`
    (`<label>: `, the field's values for Bool / Choice / Theme with their labels as annotations, `require_match`
    false for Number / Path, `initial` = the current value) whose accept calls `set_setting(key, text)`.
  - `mb::load_theme` (`Load custom theme: `, history `"theme"`): `"system"` then the ten ids, annotation
    `"dark"`/`"light"` and the theme name; `preview` → `preview_theme(id)` (`"system"` → `restore_theme`), `restore` →
    `restore_theme`, accept → `set_theme(text)`.

- [ ] **Step 1: Write the failing tests** (headless):
  - `mx_lists_registry_with_keys`: `alt-x` → the candidates include `narrow-to-subtree` with annotation starting `"C-x n s  "`
    and no `previous-line` (motion, `in_mx: false`); in the Windows preset `ctrl-shift-p` opens it with
    `narrow-to-subtree`'s annotation starting `"Ctrl+X N S  "`; `close-tab` is absent with no tab open (`HasTab`).
  - `mx_runs_the_command`: point on `** A1`, `alt-x`, type `narrow sub`, `enter` → `narrow_bar()` is `Some`;
    `histories().get("M-x").recent[0] == "narrow-to-subtree"`; reopen → `narrow-to-subtree` is the first row.
  - `escape_x_opens_mx`: Emacs, focus the editor, `escape` then `x` → `minibuffer()` prompt is `"M-x "`.
  - `describe_command_echoes`: `ctrl-h x`, type `widen`, `enter` → `echo() == "widen (C-x n w): <widen's description>"`.
  - `describe_key_reads_strokes`: `ctrl-h k`, then `ctrl-x`, `n`, `s` → `echo()` starts `"C-x n s runs narrow-to-subtree"`,
    the view is not narrowed; `ctrl-h k`, `ctrl-q` → `"C-q is undefined"`.
  - `customize_variable_sets`: `alt-x customize-variable`, choose `show_markup`, choose `true` → `show_markup()` and the file say true.
  - `load_theme_previews_and_restores`: stored `doom-one`; `alt-x load-theme`, type `nord`, park past `PREVIEW_MS` →
    `theme_id() == "doom-nord"`, the file still `doom-one`; `ctrl-g` → `"doom-one"`; again and `enter` on `doom-gruvbox`
    → `theme_id()` and the file are `doom-gruvbox`.
- [ ] **Step 2:** Run `cargo test -p en-app --test mb_commands`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(minibuffer): M-x, describe-key, describe-command, customize-variable, load-theme`.

### Task 13b: find-file, open folder, switch buffer

**Files:**
- Create: `crates/en-app/src/paths.rs` (pure), `crates/en-app/tests/{paths.rs, mb_files.rs}`
- Modify: `crates/en-app/src/{mb_commands.rs, minibuffer.rs, workspace.rs}`

**Interfaces:**
- Consumes: Tasks 12b-1, 12b-2 and 13a (12b-2's `mb::backspace` fallthrough); `Workspace::{open_file, open_folder_at, root}`; `org_index::protect::check_not_protected`
  (not needed for reads; open folder sets the root as plan 2's dialog does); `Histories::get("file")`; the dock's tabs.
- Produces:
  ```rust
  // en_app::paths (pure; reads directories, never writes)
  pub fn expand(input: &str, home: &Path) -> PathBuf;            // "~/" → home; "//" or "~/" after text restarts there (vertico-directory's shadowed path)
  pub fn split_dir(input: &str) -> (&str /* dir part, ends with '/' */, &str /* rest */);
  pub fn delete_component(input: &str) -> Option<String>;        // "~/org/notes/" → "~/org/"; "/a/" → "/"; "~/" and "/" → None; not ending '/' → None
  pub fn list_dir(dir: &Path, folders_only: bool) -> Vec<(String /* name, folders end '/' */, Option<u64> /* size */, Option<SystemTime>)>; // dot-files last, folders first, then by name
  ```
  - `mb::find_file` (`Find file: `, history `"find-file"`, `SortMode::Keep`, require match false, `initial` = the
    active file's folder or the root, with `~/` for the home prefix): candidates are the entries of the input's
    directory (`refresh` lists the directory when `split_dir`'s dir part changes); text = dir part + name, annotation
    = size and modified time (marginalia; folders: none); Tab completes the common part; Enter on a folder candidate
    inserts it (vertico-directory-enter) instead of accepting; accept of a file → `open_file(path)`; a path that does
    not exist → `message("No such file: <path>")` (read-only: nothing is created); a non-`.org` file opens as plan 2
    does for any file. `mb::backspace` with an input ending `/` and an empty rest → `delete_component` (a whole
    component); otherwise it falls through.
  - `mb::open_folder` (`Open folder: `, folders only, history `"open-folder"`): accept → `open_folder_at(path)`; the
    candidate `./` (the input's folder itself) is listed first.
  - `mb::switch_buffer` (`Switch to buffer: `, history `"switch-buffer"`): sources "Tabs" `t` (open tabs, annotation
    the path and ` · narrowed`), "Recent files" `r` (`histories().get("file").recent` minus open tabs, existing files
    only, annotation the folder), "Files" `f` (every indexed file not already listed, annotation the folder); accept →
    activate the tab or `open_file`.

- [ ] **Step 1: Write the failing tests:**
  - `tests/paths.rs` (plain): `expand("~/org/a.org", "/h")` is `/h/org/a.org`; `expand("/x/~/y", "/h")` is `/h/y`;
    `expand("/x//etc/", "/h")` is `/etc/`; `split_dir("~/org/no")` is `("~/org/", "no")`; `delete_component("~/org/notes/")`
    is `Some("~/org/")`, `delete_component("/a/")` `Some("/")`, `delete_component("~/org/no")` `None`; `list_dir` on a
    tempdir with `b.org`, `a/`, `.hidden` → names `["a/","b.org",".hidden"]`, `a/`'s size `None`.
  - Headless `tests/mb_files.rs` (tempdir root with `notes/roof.org`, `a.org`, `b.org`; a fake home):
    - `find_file_lists_and_opens`: `ctrl-x ctrl-f` → input is `"<root>/"` (or `~/…` under the home); type `no` → one row
      `"notes/"`; `tab` → input ends `"notes/"`, rows `["roof.org"]` (folder rows end `/`); `enter` → `notes/roof.org` is the active tab.
    - `backspace_deletes_a_component`: input `"<root>/notes/"`, `backspace` → `"<root>/"`; then type `x`, `backspace` → `"<root>/"` (one character).
    - `tilde_goes_home`: type `~/` after the initial input → rows are the fake home's entries.
    - `missing_file_is_a_message`: type `nope.org`, `alt-enter` → `echo() == "No such file: <root>/nope.org"`; no file created.
    - `open_folder_sets_root`: `ctrl-x d`, choose another tempdir, `enter` → `root()` is it and the index restarts.
    - `switch_buffer_groups`: open `a.org`, then open and close `b.org`: `ctrl-x b` → headers `["Tabs","Recent files","Files"]`,
      Tabs `["a.org"]`, Recent `["b.org"]`, Files `["notes/roof.org"]`; type `r ` → only `b.org`; `enter` → b.org's tab.
- [ ] **Step 2:** Run `cargo test -p en-app --test paths --test mb_files`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(minibuffer): find-file, open folder, switch buffer`.

### Task 13c: consult-line and consult-outline

**Files:**
- Modify: `crates/en-editor/src/editor.rs`, `crates/en-editor/tests/reveal.rs`,
  `crates/en-app/src/{mb_commands.rs, workspace.rs}`, `crates/en-app/tests/mb_commands.rs`

**Interfaces:**
- Consumes: Tasks 11b (`reveal_point`, `set_marks`), 12b-1, 12b-2, 12c-1; the active editor's `document()` (text, outline) and `point()`.
- Produces:
  ```rust
  // en_editor (the saved view for restore; OrgEditor has `view()` but no setter and no scroll accessor today)
  #[derive(Debug, Clone, PartialEq)] pub struct ViewState { /* point, View (Clone), the list's scroll offset */ }
  impl OrgEditor { pub fn view_state(&self) -> ViewState; pub fn restore_view_state(&mut self, s: ViewState, cx: &mut Context<Self>); }
  ```
  - `mb::consult_line` (`Go to line: `, history `"consult-line"`, `SortMode::Keep`, require match): one candidate per
    non-blank line of the active file, text = the line (tabs → spaces), annotation = its line number, payload
    `Point(line start)`; `select` = the line holding point; `preview` → `reveal_point(start, 1/3)` and `set_marks` of
    the matched ranges in that line (offset by its start); `restore` → `restore_view_state` of the `view_state()` saved at open (the point, folds and scroll as they were) and `set_marks(vec![])`; accept → keep the place, clear marks, record a visit.
  - `mb::consult_outline` (`Go to heading: `, history `"consult-outline"`, `SortMode::Keep`): the active file's
    headings, text = `"*"`×level + `" "` + olpath joined `"/"` (consult's format; `olpath` already ends with the heading's own title, so the title is not added again), annotation = TODO and tags,
    payload `Point(line_start)`; preview/restore/accept as consult-line, accept → `jump_to_heading`.
  - With no editor (`HasTab` false or a non-editor tab) both say `message("No file")`.

- [ ] **Step 1: Write the failing tests** (headless, the editor on `"* A\n** A1\nbody roof\n* B\nroof two\n"` OVERVIEW):
  - `consult_line_starts_at_point`: point on `* B` → `alt-g l` → the selected row's text is `"* B"`; Windows preset `ctrl-f` opens it.
  - `consult_line_previews_and_restores`: type `roof`, park past `PREVIEW_MS` → the editor's point is on `"body roof"`
    (revealed, a drawn row) and `marks()` slices to `"roof"`; `ctrl-g` → the point is back on `* B`, `"body roof"` is
    hidden again (fold restored), `marks()` empty.
  - `consult_line_accept_keeps_place`: type `two`, `enter` → point at `"roof two"`'s start; `alt-left` returns to `* B`.
  - `consult_outline_lists_headings`: `alt-g o` → rows `["* A", "** A/A1", "* B"]`; type `a1`, `enter` → point at `** A1`.
  - en-editor `reveal.rs` `restore_view_state_round_trips`: fold and move, `restore_view_state(saved)` gives back
    the saved point, `view()` and first drawn row.
  - `no_file_message`: no tab open → `alt-g l` → `echo() == "No file"` (the command is `HasTab`, run through `run_command`).
  - `m_s_is_free`: Emacs preset, `alt-s` is not bound in any context (en-ext: no row has keys starting `"alt-s"`).
- [ ] **Step 2:** Run `cargo test -p en-editor --test reveal -p en-app --test mb_commands`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(minibuffer): consult-line and consult-outline with live preview`.

### Task 14: full gate, Windows timings and the user's visual check (parts A and B)

**Files:**
- Modify: `docs/perf.md` (a "Navigation shell" section), `CLAUDE.md` (plan 3's new keys in one line: `M-x`, `M-r`,
  `C-\`, `C-c s`, `C-x b`, `C-x C-f`, `M-g l`, `M-g o`)

- [ ] **Step 1:** Run `tools/gate.sh --full` (adds en-search's and the matcher's `#[ignore]` budgets in release, the
  corpus check and the Windows build). Expected: `gate: passed`.
- [ ] **Step 2:** Run `tools/run-windows.sh --build`, then `tools/run-windows.sh bench-search '\\wsl.localhost\<distro>\home\<user>\org' "roof" "meeting notes" "the a"`
  and the same over `C:\Users\<user>\Documents\org`, and `tools/run-windows.sh app --timing <largest file>`. Record the
  lines in `docs/perf.md`. A query median over 50 ms is written up with what it spends and the issue waits on the user
  with the numbers (`tools/board.sh wait`).
- [ ] **Step 3:** Commit `docs: navigation shell timings on Windows`.
- [ ] **Step 4:** Ask for the visual check: `tools/board.sh wait <#this issue> "Visual check on Windows: run
  tools/run-windows.sh app --root '\\wsl.localhost\<distro>\home\<user>\org' and try …"`, with this checklist:
  - **Themes:** View ▸ Theme through all ten (headings take doom's level colours; molokai is the default); System
    follows the Windows light/dark switch; `M-x load-theme` previews while moving and `C-g` puts it back.
  - **Presets:** Settings ▸ Keys: switch Emacs → Windows → macOS → Emacs; in Windows `Ctrl+P`, `Ctrl+Shift+F`,
    `Ctrl+,`, `Ctrl+W`, a lone Alt opens File, `Alt+V` opens View; in Emacs `C-n`/`C-p` move, `Esc x` is `M-x`.
  - **Menu bar:** each menu's items and key labels, disabled Edit items, F10 (also in zen).
  - **Settings page:** every control applies at once and survives a restart; Keys table.
  - **Search overlay:** `C-\` text search over the whole folder (typing never stutters; the excerpt marks the words;
    the preview shows rendered headings with the match a third down); Tab cycles Text / Headings / Files / Tabs;
    `M-r` with outline paths, TODO and tags; `C-c s`; Enter lands on the match.
  - **Minibuffer:** `M-x` with keys and descriptions on the right, list above the prompt, `12/340` count, `C-n`/`C-p`
    wrap, `C-v`/`M-v`, `M-<`/`M->`, Tab, `M-RET`, `M-p`/`M-n` after a restart (history kept), the
    `minibuffer_reverse` setting; orderless: `!x`, `=x`, `^x`, `x$`, `~x`, `%x`, a capital letter makes it case-sensitive,
    each word in its own colour.
  - **Commands:** `C-x C-f` (Backspace after `/` removes a folder, `~/` goes home), `C-x d`, `C-x b` groups and `t `/`r `/`f `
    and `<`, `M-g l` and `M-g o` previews and `C-g` restore, `C-h k`, `C-h x`, `M-x customize-variable`.
  - **Embark:** `C-.` on a file, a heading and a command; `C-,` collects into a tab.
  - **Echo area:** messages ("Theme: …", "Saved settings") at the bottom, cleared by the next key.

  The user's notes become follow-up issues; the plan is done when the user resumes the issue.


## Notes for later plans

- **Plan 4 (editing) key collisions to settle:** the user's Emacs binds `M-s` to `save-buffer` (`bind-key*`); plan 3
  keeps `M-s` free in the Emacs preset (consult-line is `M-g l`, consult-outline `M-g o`, consult's `M-g` family; the
  design's `M-s l` / `M-s o` were changed for this), so plan 4 binds save on `M-s` (and `C-x C-s`). Emacs `C-w` is kill-region and
  `C-o` open-line, while the Emacs preset keeps plan 2's `ctrl-w` close-tab and `ctrl-o` open dialog (`C-x k` already
  closes tabs). Windows `ctrl-x` (Cut) would make `ctrl-x` a full binding and the prefix of `ctrl-x n s/w`, so the
  Windows narrow keys must move when Cut is bound. The Edit menu's items get their keys from the registry then.
- Escape-as-Meta maps one stroke only (`meta_command`), so `Esc g l` is not `M-g l`; a later plan could arm a
  two-stroke Meta prefix.
- The macOS preset's `cmd-` is the Win key when run on Windows (many Win+ keys are the OS's); it is meant for a
  later macOS build.
- Light themes' heading levels 6-8 are very pale (doom lightens on light backgrounds); a later tweak could darken
  instead for light themes (user's call).
- Plugins (org-roam, dailies) will add commands: the registry's static slices become a runtime registry then; the
  `Command`/`Binding` shapes stay.
- User theme files and a keymap editor (design non-goals) read and write the same `DoomTheme` and table shapes.
