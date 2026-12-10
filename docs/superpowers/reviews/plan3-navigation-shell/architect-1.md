# Plan 3 (navigation shell): architect ruling 1

Plan: `docs/superpowers/plans/2026-11-18-emacsnext-plan3-navigation-shell.md`. Code checked: `.worktrees/plan2-viewer/crates/`
(plan 2, including follow-ups 18-19), gpui-pre 0.3.11, gpui-base 0.9.0, gpui-component 0.9.0, nucleo-matcher 0.3.1.

**Bar.** A finding blocks if it breaks behaviour or existing tests; if an implementer cannot do the task from its text
(ambiguous, wrong API, a value that contradicts the code, a dependency on a later task); if it names an API that does
not exist in gpui-kit 0.9.0 / gpui-component 0.9.0 / gpui-pre 0.3.11; if it breaks the safety boundary (user files
read-only; the only writers are `app_data.rs` and `cache.rs`, into the app data folder); if a budget cannot be met or
measured; or if a task is too big for one ~30-turn brief. Everything else is a numbered minor.

## Verdict: APPROVE WITH FIXES

The architecture holds. Live preset switching by key-context tags works with GPUI's predicates: `Descendant` lets the
tag sit at any ancestor (`keymap/context.rs:303`), and a binding whose tag is not on the path is skipped before both
matching and pending (`keymap.rs:202`). So nothing has to be rebound, and gpui-component's own rows survive. Within
each preset the key tables have no conflicts, no shadowing and no prefix clashes. The Org keys are in all three
presets, no row starts with `alt-s`, and no `escape …` rows exist. The doom tables are complete: 10 themes × (40 + 13
+ 32 fields), 480 hex values. The spot-checked derived colours match the formula, and the contrast claims hold
(fg/bg ≥ 4.75, levels 1-3 ≥ 2.71). nucleo-matcher 0.3.1 exists (MPL-2.0) with `Matcher`, `Config`, `Utf32Str`,
`pattern::{Atom, AtomKind, CaseMatching, Normalization}`. These also exist: `ScrollHandle::bounds_for_item`,
`ScrollStrategy::{Top, Center, Bottom, Nearest}`, `StyledText::with_highlights`, `background_spawn`,
`write_to_clipboard`, `observe_window_appearance`, `context_stack`. `InputState::set_value` really does mute events
(gap 1). Gap 3's primary route works: when a handler calls `cx.propagate()`, GPUI moves on to the next matched
binding (`window.rs`, the `for binding in match_result.bindings` loop), which is Input's `backspace`. Gap 2's
`NoAction` row works: NoAction suppresses Input's `ctrl-x` cut at the same depth, and the later-bound `ctrl-x b` stays
pending (`keymap.rs:229-268`). Without that row the prefix would still be pending, but GPUI would wait 1 s.

Seven fixes below, then the splits.

## Blocking

**B1. Key-down listeners never see bound or pending keys (Tasks 2, 7, 13a).** In gpui-pre 0.3.11,
`dispatch_key_event` runs in this order: interceptors, then keymap matching (on a *pending* match it returns at
once), then the bound action (on a handled action it returns), then `finish_dispatch_key_event` →
`dispatch_key_down_up_event`, the only place `capture_key_down` listeners run (`window.rs:6268-6506`). Plan 2 already
hit this (comment in `Workspace::leave_zen`, `workspace.rs:625`). The consequences:
- Escape is bound to `app::leave_zen`, which always handles it. So the Workspace's `capture_key_down` never sees
  Escape, and Escape as Meta never arms (`escape_x_runs_mx`, `escape_x_opens_mx` fail).
- The echo clear "on the next key-down" never runs for a bound key (`message_clears_on_next_key` presses `down`, and
  it fails).
- `describe-key`'s one-shot `capture_key_down` never sees `ctrl-x` (pending) or `ctrl-x n s` (bound): the view
  narrows and `describe_key_reads_strokes` fails.
- `AltTap::key()` fed from key-downs misses `alt-v`, so releasing Alt after Alt+V would also open File.

Replace Shared interfaces ▸ "Escape as Meta", sentence 2, with:
> Instead the Workspace registers one `cx.intercept_keystrokes` listener at build (keep the `Subscription`; the
> closure holds a `WeakEntity<Workspace>`). Interceptors run before key matching, and `cx.stop_propagation()` in one
> prevents action dispatch (`app.rs` `intercept_keystrokes`). On every keystroke it first clears the echo area, then:
> an unmodified `escape` arms Meta when `event.context_stack` holds no `Input` context (and lets the key through, so
> Escape still leaves zen or clears the filter); while armed, the next keystroke with no ctrl/alt/cmd runs
> `meta_command(Emacs, key)` through `run_command` if it is `Some` and calls `cx.stop_propagation()`; any other key
> disarms.

In Task 2 Step 3, replace "Escape as Meta and the echo clear live in one `capture_key_down` listener on the Workspace
node." with "Escape as Meta and the echo clear live in the Workspace's keystroke interceptor (above); no
`capture_key_down` is used for them."

In Task 7, replace "(`AltTap` fed from `window.on_modifiers_changed` and key-downs)" with "(`AltTap::modifiers` fed
from `window.on_modifiers_changed`, `AltTap::key` from the Workspace's keystroke interceptor, which sees every
keystroke, bound ones included)".

In Task 13a `mb::describe_key`, replace "arms a one-shot `capture_key_down` on the Workspace" with "arms the
Workspace's keystroke interceptor in describe mode: while armed, each keystroke is collected and
`cx.stop_propagation()` is called, so nothing is matched or dispatched,".

**B2. Tagging the editor rows breaks en-editor's key tests (Task 2).** `en-editor/tests/keys.rs::open` puts a bare
`OrgEditor` in `Root`, with no `preset_emacs` node above it. Once `en_editor::bind_keys` binds
`preset_emacs > OrgEditor`, none of its 18 tests receives a key. Add `crates/en-editor/tests/keys.rs` to Task 2 Files.
Add to Task 2 Step 3:
> "In `en-editor/tests/keys.rs`, `open` builds a small wrapper view whose root is
> `div().key_context("preset_emacs").size_full().child(editor)`; the tests are otherwise unchanged and must stay
> green."

**B3. Removing the old binder breaks nine plan 2 test files (Task 2).** `filter_ui`, `narrow_icon`, `zen`,
`open_dialogs`, `workspace`, `panels`, `view_memory`, `tabs` and `sidebar_resize` (plus `main.rs`) call
`en_app::bind_keys(cx)`. Replace "Remove the old single-table binder in `workspace.rs`." with:
> "Replace the body of `en_app::bind_keys` (keep the name and its re-export; it stays the one entry point for
> `main.rs` and every test) with `commands::bind_all(cx); en_editor::bind_keys(cx);`."

**B4. `run_command` takes focus away from the editor (Task 2).** "…else the Workspace's" focuses the Workspace node
for every `app::`, `search::` and `mb::` id. After `M-x toggle-show-markup` (12b refocuses the editor, then runs
`accept` → `run_command`) the editor has lost focus, and `C-n` stops working until the user clicks. A key press never
does that, which breaks "a menu, M-x and a key do the same thing". Replace Task 2 Step 3's `run_command` bullet with:
> "`run_command`: build the action (Err with the GPUI error text). For an `editor::` id, focus the active editor's
> focus handle (Err `"no editor"` if there is none). For any other id, keep the current focus when
> `self.focus.contains_focused(window, cx)`; otherwise focus the Workspace's handle. Then `window.dispatch_action`
> (deferred, so calling it from inside a Workspace update is safe)."

**B5. The en-ext tests cannot pass as written (Task 1).** "keep `every_binding_names_a_command`": that test also
asserts every command has a binding, and that contexts are only `Workspace`, `Workspace > Input` or `OrgEditor`.
Plan 3 has unbound commands (`load-theme`, `about`, `undo`…, most rows in Windows/macOS) and three new contexts.
`names_are_unique_and_kebab` also fails on the table's `—` names (zen's Escape row, `app::menu_*`, every
Minibuffer-local and overlay row), and 12b's `NoAction` row has no command string. Replace that clause in Task 1
Step 1 with:
> "rewrite `every_binding_names_a_command`: for each preset, every row's `command` is a registry id or
> `"zed::NoAction"`, and its context is one of `Workspace`, `OrgEditor`, `SidebarFilter > Input`,
> `Minibuffer > Input`, `SearchOverlay > Input` (drop the 'every command is bound' half)."

Add to "The tables":
> "A command whose name cell is `—` (zen's Escape row `app::leave_zen`, `app::menu_*`, the Minibuffer-local and
> search-overlay rows) gets `in_mx: false` and the name made from its id: `::` and `_` become `-`
> (`app::leave_zen` → `app-leave-zen`, `mb::page_down` → `mb-page-down`). The `NoAction` rows (Task 12b) use
> command `"zed::NoAction"`, are bound with `cx.build_action("zed::NoAction", None)`, and are skipped by
> `key_label`, `meta_command`, `shadowed` and `prefix_clashes`."

**B6. Task 7 names a private gpui-component method.** `PopupMenu::menu_element_with_check_and_disabled` is a private
`fn` in gpui-component 0.9.0 (`menu/popup_menu.rs:667`). Replace it in Task 7 Consumes with:
> "`.item(PopupMenuItem::element(builder).action(action).checked(checked).disabled(disabled))` (all public;
> `popup_menu.rs:86, 146-181`; the check column is drawn for an item whose `checked` is true, `popup_menu.rs:1320`)"

**B7. consult restore needs an editor API that does not exist (Task 13c).** "restore → the point, folds and scroll as
they were before (save them at open)": `OrgEditor` exposes `view()` but has no setter, and no scroll accessor
(`editor.rs` public API: `new … widen_view`). Task 13c's Files do not include en-editor. Add
`crates/en-editor/src/editor.rs` and `crates/en-editor/tests/reveal.rs` to Task 13c Files, and to Produces:
> ```rust
> #[derive(Debug, Clone, PartialEq)] pub struct ViewState { /* point, View (Clone), the list's scroll offset */ }
> impl OrgEditor { pub fn view_state(&self) -> ViewState; pub fn restore_view_state(&mut self, s: ViewState, cx: &mut Context<Self>); }
> ```
> "with an en-editor test `restore_view_state_round_trips`: fold and move, `restore_view_state(saved)` gives back
> the saved point, `view()` and first drawn row."

## Splits

- **Task 12b (required):** 13 tests across six features, too much for one brief.
  - **12b-1:** the en-ext rows (`mb::backspace`, the Emacs `ctrl-x` NoAction rows, the `prefix_clashes` exemption
    and its test); `completing.rs` types; the Minibuffer view (layout, echo when idle, sync and background
    filtering); keys next/prev/page/first/last/accept/accept_input/quit; the two new settings fields. Tests:
    `echo_when_idle`, `completing_read_filters_and_accepts`, `reverse_layout_and_keys`, `rows_setting_limits`,
    `alt_enter_accepts_input`, `quit_keys`, `big_candidate_set_off_thread`, the en-ext test.
  - **12b-2:** Tab insert and refresh (gap 1), history keys, Backspace fallthrough with narrowing and widen,
    recursive minibuffers, `ctrl-x` inside the prompt. Tests: `tab_inserts_and_refreshes`, `history_keys`,
    `backspace_falls_through`, `narrow_and_widen`, `recursive_minibuffer`, `ctrl_x_prefix_inside_minibuffer`.
- **Task 7 (required):** nine tests and a click-driven PopupMenu.
  - **7a:** `menu_rows`, `MenuRow`, `AltTap`, `toggle_sidebar` and `sidebar_visible`, opening a menu (F10, Alt+letter
    in Windows, lone Alt). Tests: `alt_tap_state_machine`, `menu_rows_follow_preset`,
    `toggle_sidebar_hides_and_saves`, `menu_state_flags`, `f10_opens_file_menu`, `alt_letter_only_in_windows`.
  - **7b:** the drawn bar, PopupMenu rows with keys, checks and disabled items, the Theme submenu, the zen strip.
    Tests: `menu_click_runs_command`, `disabled_edit_items_do_nothing`, `f10_in_zen_shows_the_bar`.
- **Task 12c (recommended):** 12c = marginalia and preview/restore (`preview_after_rest_and_restore_once`,
  `annotation_right_aligned`); 12d = embark act and collect (the other five tests). 12c-12d is the heaviest
  remaining pair.
- Task 2 is at the limit but stays one brief once B1-B4 are in, because its interceptor, binder and `run_command` are
  each small.

## Minors

1. `HeadingEntry.olpath` already ends with the heading's own title (`org_core::outline_path`: "Titles from the root
   ancestor down to `idx`"). Task 11c's `heading_items` text "olpath / … / title" would give `Projects / Roof / Roof`.
   Write "olpath joined `" / "`" there, and in 11a ("the hit's outline path") and 13c ("olpath joined `"/"`"). The
   tests already expect this.
2. The Minibuffer-local and overlay rows are "the same in every preset", so in Windows and macOS `ctrl-v` in the
   prompt pages down instead of pasting, while Ctrl+X still cuts. Consider making `ctrl-v`, `alt-v`, `ctrl-n`,
   `ctrl-p`, `alt-<` and `alt->` Emacs-only there (the user's call; design §2 lists Emacs keys).
3. Gap 3's fallback ("moves into the minibuffer node's `capture_key_down`") would not fire either, because Input's
   own `backspace` binding handles the key first (B1). If the fallback is ever needed, use the interceptor.
4. gpui-base's Input binds `ctrl-h` (Replace), `ctrl-f` (Search), `ctrl-a` (SelectAll on Linux/Windows) and `ctrl-.`
   in `Input`. `C-h k` / `C-h x` typed in a text box still work (the longer Workspace row is pending), but `C-h` alone
   waits 1 s, and Emacs `C-a`/`C-f` in the prompt select all or do nothing. Review Focus 2 only covers our own rows;
   say so.
5. `open_dialogs.rs:69` asserts a `("ctrl-x ctrl-f", "app::open_file")` binding exists (not only a key press).
   Task 1's note should also cover that list.
6. `run_command` ignores `enabled`. State that handlers guard themselves (e.g. `close_tab` with no tab does nothing),
   because keys and run_command reach disabled commands.
7. Corpus memory is not stated or measured: about 16 B per token × ~3 M tokens ≈ 48 MB, plus 20 MB of text, plus the
   vocabularies. Have `bench-search` print an approximate resident size (`bytes()` plus token count × 16), and note
   that the user's 17.8 MB corpus costs about 70 MB.
8. Escape as Meta for `<` and `>`: on most layouts these keystrokes carry `shift`, so "no modifiers" rejects
   `Esc <`. Ignore shift for non-letter characters.
9. The design (§2 Live preview) says "a file opens in a preview tab" for file candidates. find-file and
   switch-buffer have no preview in the plan. Record this as a spec change or add a preview.
10. Task 3's `blend` in f32: `1.0 - t` is inexact for t = 0.2 or 0.15. The tables are authoritative, so add a test
    that every derived table value equals the formula (levels 4-8 of themes without overrides) to catch an
    off-by-one in rounding.
11. GPUI already turns a lone-modifier release into a keystroke `alt` (`window.rs:6278-6310`). `AltTap` could simply
    watch for that keystroke in the interceptor; optional.
12. Task 2 declares about 40 actions, all of which need handlers or placeholders before `every_preset_row_loads`
    passes. List the placeholder ids explicitly in Task 2's brief so the implementer does not have to infer them
    from the tables.

## Fix check (diff c62b798..3c12b0f)

**Verdict: PASS.** Each finding checked against the fix diff only.

- **B1** resolved: all four replacements are in (Shared interfaces ▸ Escape as Meta, Task 2 Step 3, Task 7a AltTap,
  Task 13a describe-key); minor 3's fallback text also points at the interceptor. APIs confirmed in gpui-pre 0.3.11:
  `App::intercept_keystrokes(FnMut(&KeystrokeEvent, &mut Window, &mut App)) -> Subscription` (`app.rs:2727`),
  `KeystrokeEvent.context_stack` (`app.rs:3609`), `App::stop_propagation` (`app.rs:2778`), checked right after the
  interceptors in `dispatch_key_event` (`window.rs:6335-6342`).
- **B2, B3, B4, B5, B7** resolved with the ruling's text (B5 in both Task 1 Step 1 and "The tables"; B7 adds
  `ViewState`, the en-editor files and `restore_view_state_round_trips` to Task 13c).
- **B6** resolved: `PopupMenuItem::element` / `.action` / `.disabled` / `.checked` are public
  (`popup_menu.rs:86, 146, 162, 181`); `PopupMenu::item(impl Into<PopupMenuItem>)` at `:737`.
- **Splits**: 12b → 12b-1 / 12b-2 and 7 → 7a / 7b as ruled, test lists match; 12c → 12c-1 / 12c-2 adopted. Later
  tasks' Consumes lines were renamed; no task consumes a later one.
- **Minors 1-10, 12** applied. Minor 2: the Emacs motions are Emacs-only in the prompt and overlay, which also keeps
  Task 1 `windows_drops_emacs_motions` and Task 9 `windows_keys_open_sources` (`ctrl-p` → Files) consistent;
  `mb::first`/`mb::last` without a key in Windows/macOS is acceptable now that the "every command is bound" half is
  dropped. Minor 11 recorded as not adopted (it was optional). `recursive_minibuffer` calling `completing_read`
  directly is sound; `ctrl_x_prefix_inside_minibuffer`'s message matches the placeholder format and `switch-to-buffer`.

New, minor (not blocking):

13. Task 7a: with a menu open, the interceptor closes it on `escape` and stops the key, but Shared interfaces would
    also arm Meta on that Escape (the menu has no `Input` context), so the next key would run as `M-<key>`. Replace
    "closes it on an unmodified `escape` (and stops the key)" with "closes it on an unmodified `escape`, stops the key
    and does not arm Meta".
