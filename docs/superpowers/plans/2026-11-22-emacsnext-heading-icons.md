# emacsnext — Heading icons and row colours — Implementation Plan

Loop label / slug: `heading-icons`. High-risk: it adds an org-core op that writes user files (Tasks 1, 3 and 4). One Opus review of the branch before it lands (Task 4's acceptance).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A heading can have its own icon and colour. They are stored as `:ICON:` / `:COLOR:` in the heading's own property drawer, with the same ids and swatches as files. Its sidebar row shows them, and in the editor its bullet is drawn as the icon, in that colour. You choose them from the heading row's right-click "Icon and Colour…" or an M-x command for the heading at the caret, using the landed picker. On top of that, the sidebar right-click menu of any file, folder or heading shows nine colour dots plus a "no colour" dot, and a coloured row tints its name as well as its glyph. Unset items look as today.

**Architecture:**
- **org-core:** `ops/property.rs` provides `set_property` / `remove_property` on heading `idx`, exactly as plan 9 Task 2a specifies them, plus one combinator `update_properties`. Emacs 30.2 goldens for heading cases are made with the existing `tools/org-golden-property.{sh,el}`.
- **org-index:** `HeadingEntry` gains `icon` and `color`, read from that heading's own drawer and never inherited. The cache `VERSION` goes from 3 to 4.
- **en-editor:** an injected `HeadingMarks` resolver, because en-editor cannot see en-app's `item_style`. A styled heading's bullet is always drawn, as its icon or as a dot in its colour.
- **en-app:**
  - `StyleTarget::Heading(HeadingRef)`.
  - `file_style.rs` writes heading styles through the same open and closed paths as files.
  - The heading row's menu item, an M-x command, and the menu's swatch row.
  - `sidebar::label_colour` tints the row name.
- **en-ext:** one more command id, M-x only.

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0` (`gpui_kit::component::menu::{PopupMenu, PopupMenuItem}`, `gpui_kit::assets::IconName`). No new dependencies. Emacs 30.2 (`/usr/bin/emacs`, Org 9.7.11) runs only in `tools/` to make goldens.

**Spec:** `docs/superpowers/specs/2026-11-21-emacsnext-sidebar-icons-design.md`, the section "Addendum, 2026-11-22: heading icons" and its row-colours line. User requests:
- 2026-11-22: "each heading should have icon", "and color".
- 2026-11-22 10:02: "right click menu should show you colors which would let you change row colors".

The landed file and folder plan, whose names this plan reuses: `docs/superpowers/plans/2026-11-21-emacsnext-sidebar-icons.md`.

**Base:** `main` at `c5ec2f5`. #254 and #255 are in flight on `fix/icons-ui`:
- #254: picker changes show at once, and the open buffer is the truth for an open file's style.
- #255: Title Case menu labels.

If #254 lands before Task 2 starts, follow its mechanism for heading rows. Until then use the one named here. Either way, #254's rule applies to headings and is tested: each pick, and its undo, shows at once, with no focus change, no save and no re-index.

**Where the code differs from the design (decided here):**
1. **The editor shows the bullet only on hover today** (`OrgEditor::bullet_visible`: hover, or the narrowed view's top heading). An icon that appears only on hover would hardly show. So a styled heading's bullet is always drawn. An unset heading keeps today's hover-only dot.
2. **A colour-only heading has no default glyph** (files use `FileText`, folders `Folder`).
   - In the editor, its bullet is the usual dot, in that colour, always shown.
   - On the sidebar row, the name is tinted and no glyph is drawn.
   - An icon-only heading draws its icon in the bullet's own colour (`heading_colors[0]`) in the editor, and in `p.muted` on the row.
3. **Plan 9's `remove_property` errors on a missing key** (`remove_missing_is_error`). The picker always sends both halves (`style_changes`), and "Default" on a heading with only an icon would then fail on `COLOR`.
   - So `update_properties(doc, idx, &[(key, Option<value>)])` is added beside the two plan-9 ops. In it, removing a missing key is a no-op.
   - `set_property` and `remove_property` are thin wrappers that keep plan 9's contract.
4. **The landed closed-file style path has no basis check**, because a file target cannot move. A heading can.
   - The closed heading path checks the `HeadingRef`'s `Basis::Disk` against the load, as `preflight_disk` does for moves.
   - Because a write changes the basis, the reference is re-taken from the index at each click.
5. **Row names are now tinted.** This changes the landed file and folder display, where the colour tinted only the glyph (coordinator's call for "row colors", recorded in the design addendum).
   - With a colour, the label uses the resolved colour, and the current file's `fg`/`muted` distinction yields to it. The current file is still marked by its accent bar.
   - The selected-row background (`p.border.opacity(0.35)`) is unchanged, and it is translucent, so the tinted name stays readable.
   - Tabs stay glyph-only, and the editor's heading text keeps its level face.
6. **The heading row's menu acts on the file today.** `open_row_menu` gives heading rows `Payload::Path(file)` and drops `IconAndColour`. The heading item instead carries `Payload::Heading { path, offset, id }`, and `embark::run_action` gains `(IconAndColour, Payload::Heading { .. })`. Embark on a heading candidate therefore also offers it, on key `c` (`i` is "copy id").
7. **The top folder row** (the root) gets no swatch row, as it gets no "Icon and Colour…" today. Every other folder, file and heading row gets one.
8. **Plan 9 Task 2b's Files list** says "Create `tools/org-golden-property.{sh,el}`". Those files now exist, landed with the sidebar-icons plan. This plan extends them, and plan 9's amendment line says so.

## Global Constraints

CLAUDE.md "Rules" and the rules of plans 2–5 and of the sidebar-icons plan stay binding. Restated and added:

- **One door.** A user file is written only by `org_store::save`, and its bytes reach disk only in `crates/org-store/src/atomic.rs`. The gate's fs-write grep is unchanged, and there is no new writer.
- **A heading change touches only that heading's drawer lines.** The added drawer, a replaced line, a removed line or a removed drawer are the only bytes that change; every other byte stays as it was.
  - A child never gets its parent's drawer edited, nor the other way round.
  - The source text is the truth, and no text is re-emitted from the tree.
- **Line endings and the BOM.**
  - An inserted line uses `Document::newline()`.
  - A heading with no final newline gets one before its new drawer.
  - The BOM is never moved.
- **The hash check is never skipped.**
  - **A closed file** is loaded once. The `HeadingRef` basis is checked against that load, the heading is resolved with `org_core::heading_matching`, and the file is saved with `Expect::File(load.disk)`, `lossy: false` and `ignore_lock: false`.
  - **An open file** changes only in its buffer: one `OrgEditor::apply(.., EditKind::Op, ..)`, one undo step. It reaches disk through plan 4's `save_file` or autosave, and is never door-written here.
- **Narrowing.**
  - A heading style in a narrowed tab is allowed when the heading's `line_start` and every splice lie inside `view().narrowed()`. A zero-width insert at the range end counts as inside.
  - Anywhere else it is refused, with nothing changed.
  - A file-level style in a narrowed tab still refuses, as it does today.
- **Refusals** happen before anything changes, with the sidebar-icons plan's Messages plus the heading rows below. "Save anyway" never applies.
- **Shows at once (#254's rule).** For an open file, closed file or folder, a pick or a swatch click changes the sidebar row, the editor bullet and the tab with no focus change and no autosave in between. For a closed file this happens once its write task resolves. Undo of a pick shows at once too.
- **Per-row work is viewport-only.**
  - A heading row's style comes from its `HeadingEntry`, looked up in `rebuild_rows`.
  - The editor resolves a heading's mark only inside `bullet_el`, which runs for drawn rows only. That costs one `Document::property(Some(hi), ..)` lookup on the already-parsed drawer, plus `style_of`.
  - Nothing is read from disk per row.
- **The popup rule (#232).** Any handler running inside a `PopupMenu`'s update closes the menu through `close_row_menu`, which uses the focus handle stored at open, and never reads the popup entity. Real-click tests cover it.
- **Keys.** The new command lives in `crates/en-ext/src/lib.rs` for all three presets, with no key ("—"). `no_conflicts`, `no_shadowing` and `no_prefix_clash` pass.
- **Tests.**
  - Headless tests use `#[gpui_kit::test]` and assert on text, bytes, rows, styles, colours as values, and echo text, never font metrics.
  - Every test write and every `create_dir_all` line ends `// gate: allowed`.
  - Lock, conflict and write tests use a tempdir and never touch `~/org` or the Windows Documents\org folder.
  - `WAYLAND_DISPLAY=` is set.
- **Every task:** test first (Expected: FAIL), implement, run `tools/gate.sh` (Expected: `gate: passed`), commit. Task 4 also runs `tools/gate.sh --full`.

### Messages added (exact text; `<name>` is the file name, `<title>` the heading's title)

| Case | Echo |
|---|---|
| Closed file's basis differs from the load | `<name> changed on disk; nothing was changed` (the landed text) |
| Heading not found (offset + olpath no longer match), open or closed | `The outline changed; nothing was changed` |
| Heading outside the narrowed part | `Widen first to change <title>'s icon` |
| M-x with the caret before the first heading | `No heading at point` |
| M-x without a tab | `No file` (the landed text) |

## Review Focus

These are for the one Opus review of the branch, and are the failures most likely to hit a user first.

1. **Setting a heading's icon changes nothing but that heading's drawer.**
   - This covers: planning lines, a `:LOGBOOK:` first, an unclosed drawer, CRLF, the BOM, the last heading with no final newline, a parent and child pair, and removing the last property.
   - → Task 1 `properties_match_emacs`, `set_keeps_other_lines_untouched`, `drawer_not_closed_is_plain_text_so_new_drawer_is_made`, `crlf_and_bom_kept`, `caret_and_splices_minimal`, `child_and_parent_drawers_apart`; Task 3 `closed_heading_crlf_bom_kept`.
2. **No write without the hash and basis checks, and no door write to an open file.**
   - This covers: the file changed in Emacs between the load and the save, the file changed since the row was drawn, a lock, a lossy file, and an open tab.
   - → Task 3 `closed_heading_hash_conflict_writes_nothing`, `closed_heading_stale_basis_refused`, `closed_heading_locked_refused`, `open_heading_never_door_written`.
3. **The right heading.**
   - Two headings with the same title, a heading that moved, and the second pick of one picker session (after the first changed the basis).
   - → Task 3 `closed_heading_two_picks_both_land`, `same_title_twin_untouched`, `moved_heading_refused`.
4. **One undo step, narrowing honoured, shown at once.**
   - → Task 3 `open_heading_one_undo_step`, `narrowed_inside_allowed`, `narrowed_outside_refused`, `heading_pick_shows_at_once`, `heading_undo_shows_at_once`; Task 2 `styled_bullet_still_narrows`.
5. **The menu swatch row cannot crash and writes through the same paths.**
   - → Task 4 `menu_swatch_real_click_sets_colour` (file, folder, heading; open and closed), `menu_swatch_none_removes_colour`, `menu_swatch_keeps_icon`.

---

### Task 1: org-core — `set_property` / `remove_property` on a heading's drawer, with Emacs goldens [high-risk]

**Files:**
- Create:
  - `crates/org-core/src/ops/property.rs`
  - `crates/org-core/tests/property.rs`
  - `crates/org-core/tests/property_golden.rs`
  - `crates/org-core/tests/golden/heading_property/<case>.{before.org,cmd,after.org|error}`
- Modify:
  - `crates/org-core/src/ops/mod.rs` (`pub mod property; pub use property::*;`)
  - `crates/org-core/src/ops/splice.rs` (`OpError` gains `BadPropertyKey`, `MultilineValue`, `NoSuchProperty`, with `message()` texts: `"Invalid property name"`, `"Property values cannot span lines"`, `"No such property"`)
  - `tools/org-golden-property.sh` (also loops `golden/heading_property/*.before.org`)
  - `tools/org-golden-property.el` (`og--cmds` accepts an optional first line `heading <n>`)

  `ops/file_property.rs` may give private helpers (line format, value trim) to `property.rs`. Its behaviour and its tests stay as they are.

**Interfaces:**
- **Consumes:**
  - `Headline { line_start, line_end, next_line, planning: Option<Range>, properties: Option<PropertyDrawer>, subtree_end, .. }`
  - `PropertyDrawer { range, entries: Vec<Property { key, value, line }> }`
  - `Document::newline()`, `Splice`, `apply_splices`, `OpResult { splices, caret }`
- **Produces** (plan 9's shared-interface signatures, verbatim, plus the combinator):
  ```rust
  pub fn set_property(doc: &Document, idx: usize, key: &str, value: &str) -> Result<OpResult, OpError>;
  pub fn remove_property(doc: &Document, idx: usize, key: &str) -> Result<OpResult, OpError>; // missing key: Err(NoSuchProperty)
  /// Each change sets (`Some`) or removes (`None`) one key of heading `idx`'s drawer, in order; a missing key's
  /// removal is a no-op here. One call, non-overlapping splices.
  pub fn update_properties(doc: &Document, idx: usize, changes: &[(&str, Option<&str>)]) -> Result<OpResult, OpError>;
  ```
  - **The caret** is the headline's `line_start`. en-app ignores it and maps its own point with `map_caret`.
  - **Keys** are non-empty, with no whitespace or `:`. Anything else gives `BadPropertyKey`.
    - Unlike `update_file_properties`, a `KEY+` key is allowed (plan 9: `set_plus_appends_line`) and appends a `:KEY+: v` line, as the goldens show.
  - **Values.** A value is trimmed of spaces and tabs; one containing `\n` or `\r` gives `MultilineValue`. An empty value is written the way the golden `set_empty_value` shows.
  - **Line format.** Lines use `format!("{:<10} {}", format!(":{key}:"), value)`.
  - **No drawer yet.** `:PROPERTIES:{nl}<lines>{nl}:END:{nl}` is inserted right after the planning line when there is one, else right after the headline (`next_line`).
    - On a last line with no final newline, `{nl}` is inserted first.
    - An unclosed `:PROPERTIES:` below the heading is plain text (the CLAUDE.md block rule), so a new drawer is made above it.
  - **Existing drawer.**
    - A key is matched case-insensitively. The first matching line is replaced in place.
    - A new key is a line inserted before `:END:`.
    - A removal deletes the line and its newline.
    - When no property lines would remain, the whole drawer `range` goes.
    - Setting the same value gives `Ok` with empty splices.
  - **Where the goldens decide.** Duplicates, `KEY+` and a drawer after `:LOGBOOK:` follow the goldens. Where Emacs and this list differ, Emacs wins and the report says so.
- **The `.cmd` format.** Lines are `set <KEY> <value>` / `delete <KEY>`, with an optional first line `heading <n>` (1-based, in file order).
  - The driver moves point to the start of the n-th headline before each op (`goto-char (point-min)`, then `re-search-forward org-outline-regexp-bol nil t n`, then `beginning-of-line`), and calls the same `org-set-property` / `org-delete-property` as the file cases.
  - Our side runs all lines in one `update_properties` on heading `n - 1`.

- [ ] **Step 1: Write the golden cases** in `golden/heading_property/`, about 20, each input written fresh, each with `heading <n>`:
  - `set_no_drawer` (`* H\nbody\n`)
  - `set_after_planning` (`* H\nSCHEDULED: <2026-11-22 Sun>\nbody\n`)
  - `set_after_logbook` (`* H\n:LOGBOOK:\n- x\n:END:\n`)
  - `set_append` (`:ID: abc` present)
  - `set_replace`, `set_replace_lowercase_key`, `set_duplicate` (the first is replaced)
  - `set_plus_key` (`set ICON+ b`)
  - `set_two_keys` (ICON then COLOR)
  - `set_empty_drawer` (`:PROPERTIES:\n:END:`)
  - `set_trailing_spaces_value`, `set_empty_value`
  - `set_crlf`, `set_bom_first_heading`
  - `set_last_no_final_newline` (`* A\n* B`, heading 2)
  - `set_unclosed_drawer` (`* H\n:PROPERTIES:\n:ICON: x\n* I\n`)
  - `set_second_of_three`
  - `set_child_not_parent` (`* P\n** C\n`, heading 2)
  - `delete_last` (the drawer goes), `delete_one` (`:ID:` stays), `delete_missing` (bytes unchanged), `delete_last_crlf`
- [ ] **Step 2: Make the goldens.**
  - Run `tools/org-golden-property.sh`. Every heading case gets an `.after.org` or an `.error`.
  - The existing file goldens must come out byte-identical: `git diff --exit-code crates/org-core/tests/golden/property` is empty.
  - Check CRLF and the BOM with `xxd`, and check that no lock or backup file appeared.
  - Commit `test(core): Emacs 30.2 goldens for heading properties`.
- [ ] **Step 3: Write the failing tests.**
  - **`tests/property.rs`** uses plan 9 Task 2a's names for the two ops, verbatim: `set_creates_drawer_after_planning`, `set_creates_drawer_without_planning`, `set_replaces_first_duplicate`, `set_plus_appends_line`, `set_keeps_other_lines_untouched`, `remove_last_property_removes_drawer`, `remove_missing_is_error`, `bad_key_and_multiline_refused`, `crlf_and_bom_kept`, `set_in_last_heading_without_final_newline`, `drawer_not_closed_is_plain_text_so_new_drawer_is_made`, `caret_and_splices_minimal`. Added:
    - `update_remove_missing_is_no_op`: `[("ICON", None), ("COLOR", None)]` on a drawerless heading gives empty splices.
    - `update_two_keys_one_call`: no overlap, and a re-parse gives both values.
    - `child_and_parent_drawers_apart`: setting on `** C` leaves `* P`'s drawer bytes alone, and the other way round.
    - `reparse_sees_values`: after each op, `Document::parse(after).property(Some(idx), "ICON")` equals the value set, or `None` after a delete.
  - **`tests/property_golden.rs`**, `properties_match_emacs`: each heading case's `apply_splices(before, update_properties(..).splices)` equals `.after.org` byte for byte.
    - An `.error` case expects `Err`, or empty splices for `delete_missing`.
    - Exceptions go in `KNOWN_DIFFS`, each with a one-line reason. A listed case that matches fails the test.
- [ ] **Step 4:** Run `cargo test -p org-core --test property --test property_golden`. Expected: FAIL.
- [ ] **Step 5:** Implement (no GPUI, no dependencies). Run the tests again (Expected: PASS) and `cargo test -p org-core --test file_property` (Expected: PASS, unchanged). Run `tools/gate.sh`. The report lists any `KNOWN_DIFFS` entry.
- [ ] **Step 6:** Commit `feat(core): heading property ops (goldens from Emacs 30.2)`.

### Task 2: index and display — heading entries carry the style; the sidebar row, the editor bullet and the tinted name draw it

**Files:**
- Modify:
  - `crates/org-index/src/entry.rs` (`HeadingEntry`, `file_entry`)
  - `crates/org-index/src/cache.rs` (`VERSION: u64 = 4`)
  - `crates/org-index/tests/` (the entry and cache test files)
  - `crates/en-app/src/sidebar_rows.rs` (`Row.style` is set for heading rows too; its doc comment changes)
  - `crates/en-app/src/sidebar.rs` (`row_el`, `label_colour`)
  - `crates/en-app/src/item_style.rs` (`heading_mark`)
  - `crates/en-editor/src/editor.rs` (`HeadingMark`, `HeadingMarks`, `set_heading_marks`, `heading_mark`, `bullet_visible`, `bullet_el`)
  - `crates/en-app/src/workspace.rs` (the resolver at editor creation, around line 2263, and on theme change, around line 724)
  - `crates/en-app/src/file_bar.rs` (the resolver at its `OrgEditor::new`, around line 164)
  - `crates/en-app/tests/item_style.rs`. Its existing `sidebar_row_shows_style` asserts "every heading row has `style == None`"; it now asserts a styled heading's row style and `None` for unstyled ones.
  - The tests that assert a styled file row's label colour is unchanged now assert the tint.
- Create:
  - `crates/en-app/tests/heading_style.rs`
  - `crates/en-editor/tests/heading_mark.rs`

**Interfaces:**
- **Consumes:**
  - `Document::property(Some(i), key)`
  - The landed `style_of`, `resolve_color`, `ItemStyle`, `Palette`
  - `OrgEditor::{heading_of_row, click_bullet, narrowed_heading}`
- **Produces:**
  ```rust
  // org-index entry.rs: HeadingEntry gains (raw trimmed strings from that heading's own drawer; never inherited)
  pub icon: Option<String>,
  pub color: Option<String>,

  // en-editor editor.rs
  #[derive(Debug, Clone, PartialEq)]
  pub struct HeadingMark { pub icon: Option<gpui_kit::assets::IconName>, pub color: Option<Hsla> }
  pub type HeadingMarks = Rc<dyn Fn(Option<&str> /* ICON */, Option<&str> /* COLOR */) -> Option<HeadingMark>>;
  impl OrgEditor {
      pub fn set_heading_marks(&mut self, f: HeadingMarks, cx: &mut Context<Self>); // notifies
      pub fn heading_mark(&self, row: usize) -> Option<HeadingMark>; // only for a heading row; reads the live document
  }

  // en-app item_style.rs: the resolver en-app installs (palette read at call time, so a theme switch applies)
  pub fn heading_marks(palette: Rc<Cell<Palette>>) -> en_editor::HeadingMarks;

  // en-app sidebar.rs
  pub fn label_colour(row: &Row, current: bool, p: &Palette) -> Hsla; // the resolved colour when row.style has one, else today's colour
  ```
  - **`bullet_visible(row)`** is: hover, or the narrowed top heading, or `heading_mark(row).is_some()`.
  - **`bullet_el`** draws a mark's icon (14 px) in `mark.color`, or in `heading_colors[0]` when the mark has no colour. A colour-only mark is the 8 px dot in `mark.color`, at full opacity.
    - The narrowed top keeps its halo behind the icon or dot.
    - The hit area, `heading-bullet-{ix}`, `click_bullet` (narrow, or widen on the top, #116) and the "Widen" tip are unchanged.
    - The icon child has the debug selector `heading-icon-{ix}`.
  - **Not inherited.** `heading_mark` and `HeadingEntry` read only that heading's own drawer: `Document::property(Some(i), ..)`, never an ancestor's and never the file drawer.
  - **The sidebar heading row** draws its icon at 13 px between the chevron and the label, in its colour or `p.muted`. A colour-only heading draws no glyph. The label uses `label_colour` for every row kind.
  - **Open files (#254).** An open file's heading rows come from the entry that `refresh_from_buffer` builds from the live buffer, or from #254's mechanism if it landed first. The editor's bullet reads the live document directly.

- [ ] **Step 1: Write the failing tests.**
  - **org-index.**
    - `heading_entry_reads_icon_and_color`: `"* H\n:PROPERTIES:\n:ICON: star\n:COLOR: red\n:END:\n"` gives `headings[0].icon == Some("star")`, `color == Some("red")`.
    - `heading_style_not_inherited`: `"* P\n:PROPERTIES:\n:ICON: star\n:END:\n** C\n"` gives `headings[1].icon == None`. A file-drawer `:ICON:` gives no heading an icon, and a heading's gives the file none.
    - `cache_v3_discarded`: a cache with `"version": 3` is not loaded, so every file is parsed. After a save the version is `4`.
  - **en-editor `tests/heading_mark.rs` (`#[gpui_kit::test]`).**
    - `styled_bullet_always_visible`: with a resolver installed and `* A` styled, `* B` not, `bullet_visible(row_of_A)` is true without hover and `bullet_visible(row_of_B)` is false.
    - `heading_mark_reads_live_doc`: an `apply` that adds `:COLOR:` changes `heading_mark` in the same turn, and undo removes it.
    - `no_resolver_no_mark`.
    - `styled_bullet_still_narrows`: a real click on `heading-bullet-{ix}` (`debug_bounds`, as in `en-app/tests/reveal.rs`) of a styled heading narrows to it, and a click on the top bullet widens (#116).
  - **en-app `tests/heading_style.rs`.**
    - `sidebar_heading_row_shows_style`:
      - The tempdir `a.org` holds `* A` with `:ICON: star`/`:COLOR: blue` and `** B` with none.
      - A's row has `style.icon.id == "star"` and colour `Swatch(Blue)`.
      - B's row has `style == None`.
    - `label_colour_tints_named_rows`:
      - A file, folder and heading row with `color: red` give `resolve_color(Red, &p)` for both `current` values, under Shine Light and Shine Dark.
      - An unstyled row gives today's colour (file current `p.fg`, else `p.muted`).
      - The top folder gives `p.accent`.
    - `editor_marks_follow_theme`: after `set_theme` to another theme, `heading_mark(row).color` is the new palette's red.
    - `unknown_heading_values_fall_back`: `:ICON: nope` and `:COLOR: chartreuse` give no mark and no row style.
- [ ] **Step 2:** Run `cargo test -p org-index`, `-p en-editor --test heading_mark` and `-p en-app --test heading_style`. Expected: FAIL.
- [ ] **Step 3:** Implement. Do not add `#[serde(default)]` to the new fields: an old cache must be discarded, or headings whose file mtime has not changed would never show their icon.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): heading icons and colours on sidebar rows and editor bullets; tinted row names`.

### Task 3: the picker and writing for headings — row menu, M-x, open and closed files, narrowing [high-risk]

**Files:**
- Modify:
  - `crates/en-app/src/file_style.rs` (`StyleTarget::Heading`, the heading arms of `set_item_style`, `current_style_choice`, `retake_heading`, `heading_icon_and_colour_at_point`)
  - `crates/en-app/src/icon_picker.rs` (it re-takes a heading target at each pick; nothing else changes)
  - `crates/en-app/src/workspace.rs` (`open_row_menu`: the heading item)
  - `crates/en-app/src/embark.rs` (the `IconAndColour` action on `Payload::Heading`, key `c`)
  - `crates/en-app/src/commands.rs` (the `#[action(name = "heading_icon_and_colour")]` and its `on_action` listener, beside `IconAndColour`; it runs through `Workspace::run_command`)
  - `crates/en-ext/src/lib.rs` (the command and "—" key rows for all three presets)
  - `crates/en-ext/tests/` (the registry test file)
  - `crates/en-app/tests/item_style_write.rs`: `row_menu_has_icon_item_for_file_and_folder` now expects the item on heading rows too
- Create:
  - `crates/en-app/tests/heading_style_write.rs`

**Interfaces:**
- **Consumes:**
  - Task 1's `update_properties`.
  - Task 2's entries and marks.
  - `outline_move::{HeadingRef, Basis}`, `Workspace::indexed_heading_ref(rel, offset, cx)` and `Workspace::buffer_heading_ref(path, idx, cx)`.
  - `org_core::heading_matching(outline, text, offset, olpath)`, which is the closed-file path's stable reference, as `outline_move::resolve` uses it.
  - The landed `style_open` / `style_closed` / `plan_style_closed` / `finish_style`, `map_caret`, `guard`, `pending`, `entry_after_write`, `refresh_from_buffer`.
  - `OrgEditor::view().narrowed()`, `org_core::heading_index_at`.
- **Produces:**
  ```rust
  // en-ext: c("app::heading_icon_and_colour", "set-heading-icon-and-colour", "Choose an icon and colour for the heading at point", true, HasTab, None)
  // key tables: "—" in preset_emacs, preset_windows and preset_macos

  // en-app file_style.rs
  pub enum StyleTarget { File(PathBuf), Folder(PathBuf), Heading(HeadingRef) } // Heading: absolute path
  impl Workspace {
      /// The target's reference as of now: an open file resolves offset + olpath in the live buffer
      /// (`buffer_heading_ref`); a closed one re-reads the index (`indexed_heading_ref`) and keeps it only if
      /// the olpath still matches. `None` means the heading is gone.
      pub fn retake_heading(&self, r: &HeadingRef, cx: &App) -> Option<HeadingRef>;
      /// `app::heading_icon_and_colour`.
      pub fn heading_icon_and_colour_at_point(&mut self, window: &mut Window, cx: &mut Context<Self>);
  }
  ```
  - **The row menu.** A heading row's menu keeps its current file items, and adds "Icon and Colour…" (#255's Title Case) built on `Payload::Heading { path, offset, id }`, so `run_action` opens the picker for `StyleTarget::Heading(indexed_heading_ref(..))`. The handler follows the popup rule.
  - **M-x.**
    - The heading at the caret is `heading_index_at(outline, point)`, and the picker opens under the tab bar for `buffer_heading_ref(path, idx)`.
    - Before the first heading it echoes `No heading at point`; without a tab, `No file`.
    - Inside a narrowed view the caret's heading is always inside.
  - **The picker.**
    - For a `Heading` target, `IconPicker::apply` calls `retake_heading` before each `set_item_style`. `None` gives `Refused("The outline changed; nothing was changed")`.
    - `live()` reads `current_style_choice`, which for a heading is the live buffer's heading drawer when open and the `HeadingEntry` when closed.
  - **An open file's heading.**
    - The refusal order is the landed one: lossy, `Pause::Conflict`, `Pause::Locked` or `emacs_lock`, guard, read-only. Then:
      - Resolve `idx` with `heading_matching` on the live document, or refuse with "The outline changed".
      - Compute `update_properties(doc, idx, &style_changes(c))`.
      - Apply the narrowing rule.
      - Apply with `OrgEditor::apply(splices, map_caret(point, &splices), EditKind::Op, cx)` in the same main-thread turn.
    - Empty splices give `Unchanged`.
    - Then `refresh_from_buffer(path)` runs (or #254's mechanism), so the sidebar row follows with no save.
  - **A closed file's heading.** This is the landed `style_closed` path, with two additions in `plan_style_closed`, before the splices:
    - The basis check: when `Basis::Disk { len, mtime }` differs from `loaded.disk`, the entry is refreshed from the load and the result is `"<name> changed on disk; nothing was changed"`.
    - The resolve: `heading_matching(&doc.outline, &doc.text, r.offset, &r.olpath)`, or "The outline changed".
    - Everything else is unchanged: `pending`, `before_door`, `opened since`, `Expect::File(loaded.disk)`, `entry_after_write`.

- [ ] **Step 1: Write the failing tests.** The root and the data dir are tempdirs.
  - **en-ext:** `heading_icon_colour_command_registered` (id, M-x name, `in_mx`, no key in any preset). `no_conflicts`, `no_shadowing` and `no_prefix_clash` still pass.
  - **`tests/heading_style_write.rs` (`#[gpui_kit::test]`).**
    - `row_menu_heading_item`: a heading row's `row_menu_labels` contain `"Icon and Colour…"`. A real click on `menu-item-Icon and Colour…` opens the picker with target `Heading` at that heading's offset, with no panic (#232).
    - `open_heading_one_undo_step`:
      - `a.org` is `"* A\nbody\n* B\n"`, open.
      - `pick_icon("star")` on B makes the buffer `"* A\nbody\n* B\n:PROPERTIES:\n:ICON:     star\n:END:\n"`.
      - `pick_swatch(Red)` adds the `:COLOR:` line.
      - Two `ctrl-/` give back exactly the original.
    - `open_heading_never_door_written`: after a pick, the disk bytes and mtime are unchanged. After `save_file` the disk equals the buffer.
    - `heading_pick_shows_at_once`: with the picker open and no focus change, after `run_until_parked` the sidebar row of B has the style and `heading_mark(row_of_B)` is set, and the disk is unchanged (no autosave has run).
    - `heading_undo_shows_at_once`: after undo of the pick, the row and the mark are gone without a save.
    - `closed_heading_written_through_door`: the disk bytes are exact, the `HeadingEntry` has the icon, and A's entry and the file drawer are unchanged.
    - `closed_heading_two_picks_both_land`: `pick_icon` then `pick_swatch` from one picker, awaiting each task, both give `Changed`, and the disk holds both lines.
    - `closed_heading_hash_conflict_writes_nothing`: the `set_before_door_write` hook rewrites the file. The result is `Refused("a.org changed on disk; nothing was changed")` and the disk keeps the hook's bytes.
    - `closed_heading_stale_basis_refused`: the file is rewritten on disk with the same heading, without a re-index, before the pick. The result is the same refusal, nothing is written, and the entry is refreshed.
    - `moved_heading_refused`: after an external edit that inserts a line above B and is re-indexed, a picker holding the old reference gives "The outline changed; nothing was changed", and the bytes are unchanged.
    - `same_title_twin_untouched`: `"* T\n* T\n"`, styling the second gives its drawer only.
    - `closed_heading_locked_refused`, `open_heading_locked_refused`, `heading_lossy_refused`: the landed texts, with bytes or buffer unchanged.
    - `narrowed_inside_allowed`: narrowed to B, picking on B or on B's child gives `Changed`.
    - `narrowed_outside_refused`: narrowed to B, picking on A from the sidebar gives `Refused("Widen first to change A's icon")`, and the buffer is unchanged.
    - `closed_heading_crlf_bom_kept`: `"\u{feff}* H\r\nbody\r\n"` with colour `teal` gives `"\u{feff}* H\r\n:PROPERTIES:\r\n:COLOR:    teal\r\n:END:\r\nbody\r\n"`.
    - `heading_default_removes_drawer`: with an icon only, `pick_default` gives `Changed` and the drawer goes (Decision 3). With `:ID:` also present, only `:ICON:` goes.
    - `mx_heading_at_point`: the caret in A's body opens the picker for A. Before the first heading it echoes `No heading at point`.
- [ ] **Step 2:** Run `cargo test -p en-ext` and `cargo test -p en-app --test heading_style_write --test item_style_write`. Expected: FAIL.
- [ ] **Step 3:** Implement. Disk reads and door writes run on `background_spawn`, and the open-file splice is computed and applied in one main-thread turn.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): heading icon and colour picker; writing through the one door`.

### Task 4: the menu swatch row — colour dots in every row's right-click menu; acceptance [high-risk]

**Files:**
- Modify:
  - `crates/en-app/src/workspace.rs` (`open_row_menu`: the swatch row; `set_row_colour`)
  - `crates/en-app/src/file_style.rs` (`set_row_colour` lives here beside `set_item_style`)
- Create:
  - `crates/en-app/tests/menu_swatches.rs`

**Interfaces:**
- **Consumes:**
  - `PopupMenuItem::element` (gpui-component 0.9.0's `ElementItem`).
  - Task 3's `StyleTarget::Heading`, `retake_heading`, `current_style_choice`, `set_item_style`.
  - `SWATCHES`, `resolve_color`.
- **Produces:**
  ```rust
  impl Workspace {
      /// Sets only the colour (`None` removes it), keeping the live icon: `current_style_choice` then `set_item_style`.
      pub fn set_row_colour(&mut self, target: StyleTarget, colour: Option<Swatch>, cx: &mut Context<Self>) -> Task<StyleOutcome>;
  }
  ```
  - **The swatch row.** A file, folder (not the top) or heading row's menu begins with one `PopupMenuItem::element` holding nine dots in `SWATCHES` order, then a "no colour" dot. It sits above "Icon and Colour…", and the item has no handler of its own.
    - Each dot is its own element with `menu-swatch-<name>` / `menu-swatch-none` debug selectors, 14 px, in `resolve_color(s, &p)`. The current colour is marked with an accent ring, and a hex set by hand marks none.
    - The no-colour dot is a hollow circle in `p.muted`.
  - **A dot's click.** It stops propagation, then:
    - `ws.update(|w| { w.close_row_menu(window, cx); w.set_row_colour(target, colour, cx).detach(); })`
    - The target is the row's file, folder or heading (a heading's `HeadingRef` taken at menu open and re-taken at click). The handler never reads the popup (#232).
  - **Same write paths.** Refusals, one undo step, the hash and basis checks and narrowing all come from `set_item_style`, and #254's rule holds.

- [ ] **Step 1: Write the failing tests** in `tests/menu_swatches.rs` (`#[gpui_kit::test]`). Every click is a real click on the dot's `debug_bounds` centre, as `tests/reveal.rs` does.
  - `menu_swatch_real_click_sets_colour`, for each target:
    - An open file: the buffer gains `:COLOR:    red` (one undo step).
    - A closed file and a closed heading: the disk gains it.
    - A folder: `folder-styles.json` gains it.
    - An open heading: the buffer gains it.
    - In each case the menu is closed, there is no panic, and the row's `label_colour` is red after `run_until_parked`.
  - `menu_swatch_keeps_icon`: with `:ICON: star` set, clicking blue keeps `star`.
  - `menu_swatch_none_removes_colour`: only the `:COLOR:` line goes, or the drawer if it was the last.
  - `menu_swatch_marks_current`: the row menu reports the current swatch (`row_menu_swatch(): Option<Option<Swatch>>`, test accessor).
  - `menu_swatch_refusal_echoes`: a locked closed file gives the landed lock text, and the menu is closed.
  - `top_folder_has_no_swatches`: the root row's menu has no `menu-swatch-*` element.
- [ ] **Step 2:** Run `cargo test -p en-app --test menu_swatches`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh` (Expected: `gate: passed`). Then run `tools/gate.sh --full` (Expected: `gate: passed`, with perf, corpus and windows-build in the log; the typing budgets on `journal(3_500_000, 7)` hold).
- [ ] **Step 5:** Commit `feat(app): colour dots in the sidebar row menu`.
- [ ] **Step 6: Acceptance (the coordinator).**
  - **The Opus review.** One Opus review of the branch, against Review Focus 1–5. The bar: blocking means it breaks behaviour, tests, or the drawer-only/one-door boundary; everything else is a ledgered minor. One fix round if it asks for one, checked by the same reviewer.
  - **The Windows check.** File its own issue, "Windows check: heading icons and row colours", with no plan label, waiting on the user:
    - `tools/run-windows.sh --build`, then `app --root '\\wsl.localhost\<distro>\home\<user>\org'` on a scratch copy;
    - in a doom theme and Shine Light, give a heading an icon and colour from the row menu and from M-x;
    - use the colour dots on a file, folder and heading;
    - confirm the bullet icon, its narrowing click, the tinted row names, and the selected-row readability.

    The loop never waits on that issue; the branch lands on its gate and the review.

## Self-review

- **Spec coverage.**
  - **Stored** in the heading's own drawer: Task 1 writes it, Task 3 uses it.
  - **Shown** on the sidebar row and as the bullet, in its colour; the bullet still narrows; unset looks as today (Task 2, Decisions 1–2).
  - **Chosen** from the row menu and M-x with the same picker, each click at once. The open file is one `Document::edit` undo step (`OrgEditor::apply`), the closed file goes through `org_store::save` with the hash check, and the narrowed rule holds (Task 3).
  - **Not inherited** (Task 2 `heading_style_not_inherited`).
  - **Row colours from the menu** (the 10:02 addition): the swatch row with the current colour marked and the menu closing on click, a real-click test (#232), and tinted names (Task 4, Task 2 `label_colour`, Decision 5).
- **Plan 9.** `set_property` / `remove_property` have plan 9's signatures, file and test names, and the `OpError` variants. The golden test is `properties_match_emacs`. Plan 9 Task 2a now builds only `set_tags`, and Task 2b adds only tag goldens (the amendment line).
- **Types across tasks.**
  - T1's `update_properties(&Document, usize, &[(&str, Option<&str>)]) -> Result<OpResult, OpError>` is what T3 feeds with `style_changes`.
  - T2's `HeadingEntry.{icon, color}` feeds `style_of`, which T3 and T4 assert on.
  - T3's `StyleTarget::Heading(HeadingRef)` is what T4's dots use.
- **Budget.** Each task is one ~30-turn brief. T1 is goldens plus a pure op, T2 is display in three crates, T3 is the write paths, T4 is one menu row plus acceptance.
- **No TBDs.** `KEY+`, duplicates, `:LOGBOOK:` order and empty values are left to the goldens, with `KNOWN_DIFFS` and the report.
