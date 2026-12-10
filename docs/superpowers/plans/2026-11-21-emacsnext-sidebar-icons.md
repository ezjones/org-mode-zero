# emacsnext — Coloured sidebar icons — Implementation Plan

Loop label / slug: `sidebar-icons`. High-risk (adds an org-core op that writes user files; Tasks 1 and 3): one Opus review of the branch before it lands (Task 3's acceptance).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A file or folder can have one icon (from a fixed set of 40) and one colour. The sidebar row and the file's tab show them. You choose them by right-clicking a file or folder row and picking "Icon and Colour…", or with an M-x command for the current file. A file keeps its choice in its file-level property drawer (`:ICON:`, `:COLOR:`). A folder keeps it in emacsnext's app data. Unset items look exactly as today.

**Architecture:**
- **org-core:** one new pure op, `update_file_properties` (with `set_file_property` / `remove_file_property` as thin wrappers), in `ops/file_property.rs`. It returns `Splice`s on the file-level drawer only. Emacs 30.2 goldens check it.
- **org-index:** `FileEntry` gains `icon` and `color`, the raw strings from the file drawer. The cache version goes from 2 to 3.
- **en-app:**
  - `item_style.rs`: the icon set, the swatches, parsing and theme resolution.
  - `folder_styles.rs`: the folder store in app data.
  - `assets.rs`: the picker icons embedded.
  - The sidebar row and the tab draw the style.
  - `icon_picker.rs`: the popover.
  - `file_style.rs`: writing. An open file is changed through `OrgEditor::apply`. A closed file goes through `org_store::load`, then `org_store::save`, then `Workspace::entry_after_write`, which is plan 5's closed-file path.
- **en-ext:** one command id, M-x only.

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0`. Picker icons come from the full Lucide catalogue in `gpui_kit::assets::IconName`, and the ones not in gpui-component's default 106 are embedded with `gpui_kit::assets::icon_assets!`. No new dependencies. Emacs 30.2 (`/usr/bin/emacs`, Org 9.7.11) runs only in `tools/` to make goldens.

**Spec:** `docs/superpowers/specs/2026-11-21-emacsnext-sidebar-icons-design.md`. User decisions: the file's icon and colour live in the file-level drawer; folder icons live in app data, keyed by the path relative to the index root, and are not synced; the app's own folder moves carry the entry.

**Base:** `main` at `2600b70`. Bug #232 (`open_row_menu`) is being fixed separately. Follow the code on main and say so in the report if it moved.

**Where the code differs from the design (decided here):**
1. **The icon set.** gpui-component's `IconName` has only the 106 icons in `default-icons.txt`. The spec's own examples (`scroll`, `feather`) are not among them.
   - The set uses `gpui_kit::assets::IconName` (all of Lucide).
   - The ids are Lucide file names (`"scroll"` is `IconName::Scroll`).
   - The non-default ones are embedded through `icon_assets!` in `assets.rs`.
2. **There is no folder move or rename in the app.** `file_move.rs` moves files only, `sidebar_drag` refuses folder drags, and the folder row menu has only Reveal and Copy path. So the store gets a pure, tested `FolderStyles::retarget`, with no caller yet. Whatever later adds folder moves must call it. This plan builds no folder move.
3. **There is no default file or folder glyph today.** A row is a chevron, a label and the hover narrow icon. "Unset looks as today" therefore means no glyph at all.
   - When only a colour is set, the row draws gpui's `Folder` or `FileText` glyph in that colour.
   - When only an icon is set, the icon is drawn in the row's muted text colour.
4. **Doom's `Pal` has no purple, pink or gray.** They map as `purple = violet`, `pink = magenta` and `gray = fg_alt`. Shine builds a `DoomTheme`, so it gets the same mapping.

## Global Constraints

CLAUDE.md "Rules" and plans 2–5's rules stay binding. Restated and added:

- **One door.** A user file is written only by `org_store::save`. Its bytes reach disk only in `crates/org-store/src/atomic.rs`. The gate's fs-write grep is unchanged, and no new writer is added.
- **The only change to a note is its file-level drawer.** Every byte outside the drawer lines that are added, replaced or removed stays as it was. The source text is the truth, and no text is re-emitted from the tree.
- **Line endings and the BOM.**
  - Inserted lines use the file's newline (`Document::newline`).
  - A BOM is never moved: a new drawer goes right after it.
- **The hash check is never skipped.**
  - **Closed files.** A closed file is loaded once (`org_store::load`), and the new text is computed from that load. It is saved with `Expect::File(that load's disk)`, `lossy` from the load and `ignore_lock: false`, so a change on disk in between is a conflict and nothing is written.
  - **Open files.** An open file is changed only in its buffer (`OrgEditor::apply`, one undo step) and reaches disk through plan 4's `save_file` or autosave. It is never door-written from outside `save_file`.
- **Refusals.** An Emacs lock (dangling counts), a lossy (non-UTF-8) file, a guard-protected path, a conflict or lock pause on the tab, or a narrowed tab refuses before anything changes, with the exact messages below. "Save anyway" never applies.
- **No new kind of file in the user's folders.** Folder styles are written only with `AppData::write("folder-styles.json", ..)`.
- **Unknown values are never errors.** An unknown icon id or colour, a bad hex or an empty value gives the default look for that half. Only the drawer's `:ICON:` / `:COLOR:` are read. `#+PROPERTY: ICON …` is ignored.
- **Keys.** The new command lives in `crates/en-ext/src/lib.rs` for all three presets, with no key ("—" in each). `no_conflicts`, `no_shadowing` and `no_prefix_clash` still pass.
- **Per-keystroke and per-scroll work is unchanged.** A row's style comes from its `FileEntry` (or the folder store), looked up when rows are built, never by reading a file. Disk reads and door writes run on `background_spawn`.
- **Tests.**
  - Headless tests use `#[gpui_kit::test]` and assert on text, file bytes, rows, styles and echo text, never font metrics.
  - Every test write and every `create_dir_all` line ends `// gate: allowed`.
  - Every lock, conflict and write test uses a tempdir. Tests never touch `~/org` or the Windows Documents\org folder.
  - `WAYLAND_DISPLAY=` is set on Linux.
- **Every task:** test first (Expected: FAIL), implement, run `tools/gate.sh` (Expected: `gate: passed`), commit. Task 3 also runs `tools/gate.sh --full`.

### Messages (exact text; `<name>` is the file or folder name)

| Case | Echo |
|---|---|
| Emacs lock, closed or open | `<name> is being edited in Emacs; nothing was changed` |
| Lossy file or tab | `<name> is not UTF-8; nothing was changed` |
| Hash conflict on a closed file | `<name> changed on disk; nothing was changed` |
| Tab paused for a conflict | `<name> has unresolved changes on disk; nothing was changed` |
| Narrowed tab | `Widen first to change <name>'s icon` |
| Guard (`SaveError::Protected(m)`) | `m` as is |
| `SaveError::Io(e)` | `Could not change <name>: <e>` |
| App data write failed | `Could not save the folder icon: <e>` |
| Success | no echo |

## Review Focus

For the one Opus review of the branch. These are the failures most likely to hit a user first.

1. **Setting an icon changes nothing in the note but the drawer.** This covers BOM, CRLF, no final newline, a `#+TITLE` first line, a heading on line 1, an unclosed drawer, and removing the last property.
   → Task 1 `property_goldens_match_emacs`, `heading_first_line_gets_file_drawer`, `unclosed_drawer_left_alone`, `bom_crlf_only_drawer_bytes`; Task 3 `closed_crlf_bom_file_kept`.
2. **No write without the hash check, and no door write to an open file.** This covers a file changed in Emacs between the load and the save, an Emacs lock, a lossy file and an open tab.
   → Task 3 `closed_hash_conflict_writes_nothing`, `closed_locked_refused`, `open_locked_refused`, `lossy_refused`, `open_file_never_door_written`.
3. **One undo step restores the file exactly.** Picking a style in an open tab is one undo step, and undo gives back the original bytes. → Task 3 `open_file_one_undo_step`.
4. **What you pick is what you see, after a restart too.**
   - Every icon in the set loads; none draws blank.
   - Files already carrying `:ICON:` show it after upgrading, because the cache version bump forces a re-index.
   - An unknown value falls back to the default look.

   → Task 2 `every_icon_loads`, `cache_v2_discarded`, `sidebar_row_shows_style`, `unknown_values_fall_back`, `swatches_follow_theme`.
5. **Folder icons never write into the user's folders, and stay with the folder.** They go to `folder-styles.json` in app data, keyed per root, and `retarget` moves an entry and its descendants.
   → Task 2 `folder_styles_retarget_carries_descendants`, `folder_styles_keyed_per_root`; Task 3 `folder_style_written_to_app_data`.

---

### Task 1: org-core — `update_file_properties` on the file-level drawer, with Emacs goldens [high-risk]

**Files:**
- Create:
  - `crates/org-core/src/ops/file_property.rs`
  - `crates/org-core/tests/file_property.rs`
  - `tools/org-golden-property.sh`, `tools/org-golden-property.el`
  - `crates/org-core/tests/golden/property/<case>.{before.org,cmd,after.org}`
- Modify:
  - `crates/org-core/src/ops/mod.rs` (`pub mod file_property; pub use file_property::*;`)
  - `.gitattributes` (`crates/org-core/tests/golden/property/* -text`)

**Interfaces:**
- **Consumes:**
  - `Document { text, outline: Outline { file_properties, preamble_end, bom, crlf, .. } }` and `Document::newline()`.
  - `PropertyDrawer { range, entries: Vec<Property { key, value, line }> }`: `range` covers `:PROPERTIES:` through `:END:` and its newline, and `line` is a property line without its newline.
  - The file drawer as `parse_file_drawer` finds it: the first preamble line that is neither blank nor a comment.
  - `Splice`, `apply_splices`.
  - Model the golden tools on `tools/org-golden-outline.{sh,el}`: the same environment (temp `HOME` and `XDG_CACHE_HOME`, `LC_ALL=C TZ=UTC`, `timeout 60 /usr/bin/emacs --batch -Q -l org`, `</dev/null`), the same raw read and write (`og--write`, so BOM and CRLF survive), and lock, backup and auto-save off.
- **Produces:**
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum PropertyError { BadKey, BadValue }
  /// Each change sets (`Some(value)`) or removes (`None`) one key of the file-level drawer, in order.
  pub fn update_file_properties(doc: &Document, changes: &[(&str, Option<&str>)]) -> Result<Vec<Splice>, PropertyError>;
  pub fn set_file_property(doc: &Document, key: &str, value: &str) -> Result<Vec<Splice>, PropertyError>;
  pub fn remove_file_property(doc: &Document, key: &str) -> Result<Vec<Splice>, PropertyError>;
  ```
  - **Keys.** A key is non-empty and contains no whitespace or `:`, and it does not end in `+`. Anything else gives `BadKey`, checked before anything is computed.
  - **Values.** A value is trimmed of spaces and tabs. A value containing `\n` or `\r`, or empty after trimming, gives `BadValue`.
  - **Line format.** A new or replaced line is Org's `org-property-format` `"%-10s %s"`: `format!("{:<10} {}", format!(":{key}:"), value)`, so `:ICON:     scroll` and `:COLOR:    red`.
  - **No drawer yet.** The drawer `:PROPERTIES:{nl}<lines>{nl}:END:{nl}` is inserted at offset `bom_len` (0, or 3 after a BOM), before any `#+TITLE` or comment. That is where Emacs puts it (checked on Org 9.7.11). An empty file becomes exactly that drawer.
  - **Existing drawer.**
    - A key is matched case-insensitively. The first `KEY` line is replaced in place.
    - A new key is a line inserted before `:END:`.
    - A removal deletes the `KEY` line and its newline.
    - If no property lines would remain, the whole `range` is deleted (Org 9.7.11 does this).
  - **No-ops.** Setting the same value, or removing a missing key, gives `Ok(vec![])`.
  - **Splices.** They never overlap, and they touch only drawer lines (plus the inserted drawer). The result always re-parses with `outline.file_properties` holding the new values.
  - **`KEY+` lines and duplicate keys** follow whatever the goldens show.
  - **`.cmd` format.** One op per line, either `set <KEY> <value>` or `delete <KEY>`. The driver runs them in order with point at `point-min`, through `org-set-property` and `org-delete-property`. Our side runs all of them in one `update_file_properties` call.

- [ ] **Step 1: Write the golden cases.** About 16, each input written fresh. The `.cmd` for each is in brackets.
  - `set_empty_file` [`set ICON scroll`]
  - `set_plain_text` (`Some text\n* H\n`)
  - `set_before_title` (`#+TITLE: T\n# c\n\n* H\n`, where the drawer goes above `#+TITLE`)
  - `set_comment_first`
  - `set_blank_lines_then_drawer` (an existing drawer after blank lines)
  - `set_append_to_drawer` (`:ID: abc` present)
  - `set_replace` (`:ICON: x` becomes `feather`)
  - `set_replace_lowercase_key` (`:icon: x`)
  - `set_two_keys` [`set ICON scroll` / `set COLOR red`]
  - `set_crlf`
  - `set_bom`
  - `set_no_final_newline` (`Some text`)
  - `delete_last` (the drawer goes)
  - `delete_one` (`:ID:` stays)
  - `delete_missing` (bytes unchanged)
  - `delete_last_crlf`
  - `set_plus_line` (`:ICON: a` / `:ICON+: b`)
- [ ] **Step 2: Make the goldens.** Run `tools/org-golden-property.sh`; every case gets an `.after.org` or an `.error`.
  - Check CRLF and the BOM with `xxd`, and check that no lock or backup file appeared.
  - Commit the goldens: `test(core): Emacs 30.2 goldens for file-level properties`.
- [ ] **Step 3: Write the failing tests** in `crates/org-core/tests/file_property.rs`.
  - `property_goldens_match_emacs`: each case's `apply_splices(before, update_file_properties(..))` equals `.after.org` byte for byte.
    - The exceptions are listed in `KNOWN_DIFFS: &[&str]`, each with a one-line comment. A listed case that matches fails the test too.
    - A difference that is a product call stays listed, and the coordinator asks the user, as plan 5 Task 2b did.
  - `heading_first_line_gets_file_drawer` (not a golden: at `point-min` Emacs would be on the heading). `* H\n` with `set ICON scroll` gives `":PROPERTIES:\n:ICON:     scroll\n:END:\n* H\n"`, and `file_properties` is `Some`.
  - `unclosed_drawer_left_alone`: `":PROPERTIES:\n:ICON: x\n* H\n"` with `set ICON y` gives the new drawer at offset 0 and every original byte after it, unchanged.
  - `bom_crlf_only_drawer_bytes`: `"\u{feff}#+TITLE: T\r\n* H\r\n"` with `set COLOR red` gives `"\u{feff}:PROPERTIES:\r\n:COLOR:    red\r\n:END:\r\n#+TITLE: T\r\n* H\r\n"`.
  - `bad_key_refused`: the keys `""`, `"A B"`, `"A:B"` and `"ICON+"` each give `Err(BadKey)`.
  - `multiline_value_refused`: the values `"a\nb"`, `"a\rb"` and `"  "` each give `Err(BadValue)`.
  - `same_value_is_no_op`, `remove_missing_is_no_op`: both give `Ok(vec![])`.
  - `reparse_sees_values`: after each golden case, `Document::parse(after).property(None, "ICON")` equals the value set, or `None` after a delete.
- [ ] **Step 4:** Run `cargo test -p org-core --test file_property`. Expected: FAIL (no `update_file_properties`).
- [ ] **Step 5:** Implement. Then run `cargo test -p org-core --test file_property` (Expected: PASS) and `tools/gate.sh` (Expected: `gate: passed`). The report lists any `KNOWN_DIFFS` entry.
- [ ] **Step 6:** Commit `feat(core): set and remove file-level properties (goldens from Emacs 30.2)`.

### Task 2: org-index and display — the entry carries the style; sidebar rows and tabs draw it

**Files:**
- Create:
  - `crates/en-app/src/item_style.rs`, `crates/en-app/src/folder_styles.rs`
  - `crates/en-app/tests/item_style.rs`
- Modify:
  - `crates/org-index/src/entry.rs` (`FileEntry`, `file_entry`)
  - `crates/org-index/src/cache.rs` (`VERSION: u64 = 3`)
  - `crates/org-index/tests/` (the existing entry and cache test files)
  - `crates/en-app/src/theme.rs` (`Palette.swatches`)
  - `crates/en-app/src/assets.rs`
  - `crates/en-app/src/sidebar.rs` (`row_el`)
  - `crates/en-app/src/sidebar_rows.rs` (`Row.style`)
  - `crates/en-app/src/workspace.rs` (`rebuild_rows`, loading the folder store)
  - `crates/en-app/src/dock.rs` (the tab bar)
  - `crates/en-app/src/lib.rs`

**Interfaces:**
- **Consumes:**
  - `Document::property(None, key)` (the file drawer only).
  - `palette_of(&DoomTheme)`, `Pal { red, orange, yellow, green, teal, blue, violet, magenta, fg_alt, .. }`.
  - `gpui_kit::assets::{IconName, Assets, icon_assets}`.
  - `AppData::read`, `sidebar_rows::rel_str`.
- **Produces:**
  ```rust
  // org-index entry.rs: two new fields on FileEntry, raw trimmed strings from the file drawer.
  pub icon: Option<String>,
  pub color: Option<String>,

  // en-app item_style.rs
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub struct IconDef { pub id: &'static str, pub icon: gpui_kit::assets::IconName, pub label: &'static str }
  pub const ICONS: &[IconDef];                        // 40 entries, picker order
  pub fn icon_by_id(id: &str) -> Option<&'static IconDef>;   // exact match after trim
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum Swatch { Red, Orange, Yellow, Green, Teal, Blue, Purple, Pink, Gray }
  pub const SWATCHES: [Swatch; 9];                    // that order; index = Palette.swatches index
  impl Swatch { pub fn name(self) -> &'static str; }  // "red" … "gray"
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum ItemColor { Swatch(Swatch), Hex(u32) }
  pub fn parse_color(s: &str) -> Option<ItemColor>;   // swatch names case-insensitive; "#rrggbb", hex digits either case
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub struct ItemStyle { pub icon: Option<&'static IconDef>, pub color: Option<ItemColor> }
  pub fn style_of(icon: Option<&str>, color: Option<&str>) -> Option<ItemStyle>; // None when neither half is known
  pub fn resolve_color(c: ItemColor, p: &Palette) -> Hsla;  // swatch from p.swatches; hex as written
  pub fn row_glyph(style: &ItemStyle, folder: bool) -> gpui_kit::assets::IconName; // the icon, else Folder / FileText

  // en-app theme.rs: Palette gains
  pub swatches: [Hsla; 9], // red, orange, yellow, green, teal, blue, violet, magenta, fg_alt

  // en-app folder_styles.rs
  pub const FOLDER_STYLES_FILE: &str = "folder-styles.json";
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
  pub struct Stored { pub icon: Option<String>, pub color: Option<String> }
  #[derive(Debug, Clone, PartialEq, Eq, Default)]
  pub struct FolderStyles { /* root (as Workspace.root's lossy string) -> rel_str -> Stored */ }
  impl FolderStyles {
      pub fn from_json(s: &str) -> FolderStyles;  // bad JSON → empty, never an error
      pub fn to_json(&self) -> String;
      pub fn get(&self, root: &Path, rel: &Path) -> Option<&Stored>;
      pub fn set(&mut self, root: &Path, rel: &Path, s: Option<Stored>); // None, or both halves None, removes
      pub fn retarget(&mut self, root: &Path, old_rel: &Path, new_rel: &Path); // the entry and every entry under it
  }

  // en-app sidebar_rows.rs: Row gains
  pub style: Option<ItemStyle>,  // set for File and Folder rows, never for Heading rows

  // en-app assets.rs
  pub struct AppAssets;           // tries the embedded picker icons, then gpui_kit::assets::Assets
  pub fn assets() -> AppAssets;
  ```
  - **The icon set.** 40 ids, all Lucide file names. Use the 40 below. If one is missing from gpui-kit-assets 0.9.0's `assets/icons/`, swap it for a neighbour and say so in the report.
    `scroll feather search book-open bookmark calendar clock star heart flag tag inbox archive briefcase folder file-text pen lightbulb brain target rocket trophy music camera image map globe house users mail message-circle code square-terminal flask-conical graduation-cap leaf sun moon coffee list-todo`.
  - **Embedding.** The ids not in `default-icons.txt` go into `gpui_kit::assets::icon_assets!(pub(crate) PickerIcons, [Scroll, Feather, ..])`. Callers of `assets()` are unchanged.
  - **Drawing a row.**
    - With a style, `row_el` draws a 13 px glyph between the chevron and the label. The glyph is `row_glyph`, coloured with `resolve_color`, or `p.muted` when there is no colour.
    - Without a style the row is unchanged, with no glyph.
    - The label's colour and weight are unchanged.
  - **The tab.** It draws the same glyph, at 12 px, before its label, for a tab whose file's entry has a style.
  - **The folder store.** `Workspace` loads it once at start from `AppData::read(FOLDER_STYLES_FILE)`, and holds it as `folder_styles: FolderStyles`. `rebuild_rows` takes folder styles from it and file styles from `FileEntry`.

- [ ] **Step 1: Write the failing tests.**
  - **org-index tests.**
    - `file_entry_reads_icon_and_color`: `":PROPERTIES:\n:ICON: scroll\n:COLOR: red\n:END:\n* H\n"` gives `icon == Some("scroll")`, `color == Some("red")`.
    - `property_keyword_not_icon`: `"#+PROPERTY: ICON scroll\n* H\n"` gives `icon == None`.
    - `heading_drawer_not_icon`: `"* H\n:PROPERTIES:\n:ICON: scroll\n:END:\n"` gives `None`.
    - `cache_v2_discarded`: a cache file written with `"version": 2` is not loaded, so `OpenStats` shows every file parsed. After a save the file's `version` is `3`.
  - **en-app `tests/item_style.rs`.**
    - `every_icon_loads`: `ICONS.len() == 40`, ids are unique, and for every def `assets().load(&def.icon.path())` is `Ok(Some(bytes))` with `bytes.starts_with(b"<svg")`.
    - `unknown_values_fall_back`:
      - `style_of(Some("nope"), Some("chartreuse")) == None`.
      - `style_of(Some("scroll"), Some("#12345g")).unwrap().color == None`.
      - `parse_color("#1A2b3C") == Some(Hex(0x1a2b3c))`.
      - `parse_color("Red") == Some(Swatch(Red))`.
      - `parse_color("#abc") == None`.
    - `swatches_follow_theme`:
      - For Shine Light and Shine Dark, `resolve_color(Swatch(Red), &p) == hex(pal.red)`.
      - `Purple` maps to `violet`, `Pink` to `magenta`, `Gray` to `fg_alt`.
      - `Hex(0x112233)` resolves to `rgb(0x112233)` under both themes.
    - `folder_styles_roundtrip`: `from_json(to_json(s)) == s`, and `from_json("{bad") == FolderStyles::default()`.
    - `folder_styles_keyed_per_root`: `set(root_a, "notes", ..)`, then `get(root_b, "notes") == None`.
    - `folder_styles_retarget_carries_descendants`: with `notes` and `notes/sub` set and `notesy` set, `retarget(root, "notes", "work/notes")` gives `work/notes` and `work/notes/sub` set, `notes` gone, and `notesy` untouched.
    - `sidebar_row_shows_style` (`#[gpui_kit::test]`): the tempdir root has `a.org` with `:ICON: scroll` / `:COLOR: blue`, `b.org` with no drawer, and folder `proj/` with a stored `{icon: "star"}`. After indexing:
      - `a.org`'s row has `style.icon.id == "scroll"` and `color == Some(Swatch(Blue))`.
      - `b.org`'s row has `style == None`.
      - `proj`'s row has `icon.id == "star"`.
      - Every heading row has `style == None`.
    - `tab_shows_style`: opening `a.org`, `Workspace::tab_style(&path)` returns the same `ItemStyle`.
- [ ] **Step 2:** Run `cargo test -p org-index` and `cargo test -p en-app --test item_style`. Expected: FAIL.
- [ ] **Step 3:** Implement. `Workspace::tab_style(&self, path: &Path) -> Option<ItemStyle>` reads the entry. Bump the cache `VERSION` to 3. Do not add `#[serde(default)]`: an old cache must be discarded, or files whose mtime has not changed would never show their icon.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): file and folder icons and colours in the sidebar and tabs`.

### Task 3: the picker and writing — right-click, M-x, open and closed files, folders [high-risk]

**Files:**
- Create:
  - `crates/en-app/src/icon_picker.rs`, `crates/en-app/src/file_style.rs`
  - `crates/en-app/tests/item_style_write.rs`
- Modify:
  - `crates/en-ext/src/lib.rs` (the command and its key-table rows)
  - `crates/en-ext/tests/` (the registry test file)
  - `crates/en-app/src/embark.rs` (`ActionId::IconAndColour`)
  - `crates/en-app/src/workspace.rs` (`open_row_menu`, `run_command`, the picker field)
  - `crates/en-app/src/outline_move.rs` (`entry_after_write` becomes `pub(crate)`; nothing else changes)
  - `crates/en-app/src/lib.rs`

**Interfaces:**
- **Consumes:**
  - Task 1's `update_file_properties`.
  - Task 2's `ItemStyle`, `ICONS`, `SWATCHES`, `FolderStyles`, `FOLDER_STYLES_FILE`.
  - `OrgEditor::apply(splices, caret, EditKind::Op, cx)`.
  - `org_store::{load, save, emacs_lock, SaveRequest, Expect, SaveError}`.
  - `Workspace::entry_after_write(path, text, &disk, cx)` (plan 5).
  - `FileState.pause` (`Pause::Locked`, `Pause::Conflict`), `AppData::write`, `embark::run_action`.
- **Produces:**
  ```rust
  // en-ext: c("app::icon_and_colour", "set-icon-and-colour", "Choose an icon and colour for the current file", true, HasTab, None)
  // key tables: "—" in preset_emacs, preset_windows and preset_macos

  // en-app file_style.rs
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum StyleTarget { File(PathBuf), Folder(PathBuf) }      // File: absolute; Folder: relative to the root, never ""
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct StyleChoice { pub icon: Option<String>, pub color: Option<String> } // None removes that key
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum StyleOutcome { Changed, Unchanged, Refused(String) }
  pub fn style_changes(c: &StyleChoice) -> [(&'static str, Option<&str>); 2]; // [("ICON", ..), ("COLOR", ..)]
  pub fn refusal_text(e: &org_store::SaveError, name: &str) -> String;     // the Messages table
  pub fn set_before_door_write(hook: Rc<dyn Fn(&Path)>);                   // test hook: between load and save
  impl Workspace {
      pub fn set_item_style(&mut self, target: StyleTarget, choice: StyleChoice, cx: &mut Context<Self>) -> Task<StyleOutcome>;
      pub fn current_style_choice(&self, target: &StyleTarget) -> StyleChoice; // what the picker starts from
      pub fn open_style_picker(&mut self, target: StyleTarget, window: &mut Window, cx: &mut Context<Self>);
      pub fn style_picker(&self) -> Option<Entity<IconPicker>>;
  }

  // en-app icon_picker.rs
  pub struct IconPicker { /* target, current choice, workspace handle */ }
  impl IconPicker {
      pub fn pick_icon(&mut self, id: &'static str, cx: &mut Context<Self>);  // keeps the colour
      pub fn pick_swatch(&mut self, s: Swatch, cx: &mut Context<Self>);       // keeps the icon
      pub fn pick_default(&mut self, cx: &mut Context<Self>);                 // removes both
  }
  ```
  - **The picker.** A popover at the row menu's position (or under the tab for M-x). It shows an 8×5 icon grid, then 9 swatches, then a "Default" button. The debug selectors are `icon-pick-<id>`, `swatch-<name>` and `style-default`, and the current icon and swatch are marked.
    - **Each click applies at once** through `set_item_style`, which for an open file is one undo step per click. The picker stays open until Escape or a click outside.
    - **Hex colours** are not offered. A hex set by hand shows as the current colour, and picking a swatch replaces it.
  - **The row menu.** `open_row_menu` adds "Icon and Colour…" (`ActionId::IconAndColour`, Embark key `i`) on file rows and on folder rows other than the top one. Heading rows don't get it. On a folder row it is kept by the `retain` next to Reveal and Copy path.
  - **The M-x command.** `app::icon_and_colour` opens the picker for the active tab's file, and echoes `No file` without a tab. It runs through `Workspace::run_command`.
  - **`set_item_style` for a file that is open in a tab.**
    - **Refusals, in this order:** lossy, `Pause::Conflict`, `Pause::Locked` or `org_store::emacs_lock(path).is_some()`, narrowed, guard (`EMACSNEXT_WRITE_GUARD=1` and `check_not_protected(path, &[])` refuses).
    - **The edit.** `update_file_properties(editor's document, &style_changes(..))` runs on the live text, and is applied in the same main-thread turn with `OrgEditor::apply(splices, caret_mapped, EditKind::Op, cx)`. Empty splices give `Unchanged`.
    - **What follows the edit.** The index entry follows through the buffer's usual refresh, and autosave writes the file. The tab is never door-written here.
  - **`set_item_style` for a closed file.** This is plan 5's closed-file path (the model is `Workspace::move_closed_same`):
    1. Insert the path into `pending`, so the file cannot be opened mid-write.
    2. On `background_spawn`, `org_store::load(path)`.
    3. Refuse if `lossy` or `emacs_lock` (Messages).
    4. Compute the splices from that load's `Document`, then `apply_splices`.
    5. Call the `set_before_door_write` hook.
    6. Call `org_store::save(&SaveRequest { path, text, expect: &Expect::File(loaded.disk), lossy: loaded.lossy, ignore_lock: false })`.
    7. Back on the main thread, remove the path from `pending`. On `Ok(disk)`, call `entry_after_write(path, text, &disk, cx)`, which re-indexes that one file. On `Err(e)`, the result is `Refused(refusal_text(&e, name))`.

    No `Basis` is used: nothing points at an offset, and the hash check covers a change on disk.
  - **`set_item_style` for a folder.** `folder_styles.set(root, rel, ..)`, then `AppData::write(FOLDER_STYLES_FILE, &to_json())`, then `rebuild_rows`. With no app data, or a failed write, the in-memory change stays and the result is `Refused("Could not save the folder icon: <e>")`.

- [ ] **Step 1: Write the failing tests.** The root and the data dir are tempdirs.
  - **en-ext.**
    - `icon_colour_command_registered`: the id `app::icon_and_colour`, the M-x name `set-icon-and-colour`, `in_mx`, no key row in any preset.
    - `no_conflicts`, `no_shadowing` and `no_prefix_clash` still pass.
  - **`tests/item_style_write.rs` (`#[gpui_kit::test]`).**
    - `row_menu_has_icon_item_for_file_and_folder`: `RowMenu.labels` contains `"Icon and Colour…"` for a file row and for `proj/`, but not for the top folder row or a heading row.
    - `open_file_one_undo_step`: `a.org` is `"#+TITLE: T\n* H\n"`, open.
      - `pick_icon("scroll")` makes the buffer `":PROPERTIES:\n:ICON:     scroll\n:END:\n#+TITLE: T\n* H\n"`.
      - `pick_swatch(Red)` adds `":COLOR:    red\n"` before `:END:`.
      - Two `ctrl-/` give back exactly `"#+TITLE: T\n* H\n"`.
    - `open_file_never_door_written`: right after a pick, the file's bytes and mtime on disk are unchanged. After `save_file` the disk equals the buffer.
    - `closed_file_written_through_door`: closed `a.org`, `set_item_style(File, {icon: "feather", color: None})` gives `Changed`.
      - The disk bytes are exactly `":PROPERTIES:\n:ICON:     feather\n:END:\n#+TITLE: T\n* H\n"`.
      - The index entry's `icon == Some("feather")`, and the row's `style.icon.id == "feather"`.
      - Other files' entries are unchanged.
    - `closed_hash_conflict_writes_nothing`: the hook rewrites `a.org` to `"* X\n"`. The result is `Refused("a.org changed on disk; nothing was changed")` and the disk stays `"* X\n"`.
    - `closed_locked_refused`: with a dangling `.#a.org` symlink, the result is `Refused("a.org is being edited in Emacs; nothing was changed")`, and the bytes and mtime are unchanged.
    - `open_locked_refused`: the same lock with `a.org` open gives the same refusal, and the buffer is unchanged.
    - `lossy_refused`: closed `l.org` containing byte `0xff` gives `Refused("l.org is not UTF-8; nothing was changed")`, and the bytes are unchanged.
    - `narrowed_tab_refused`: the result is `Refused("Widen first to change a.org's icon")`, and the buffer is unchanged.
    - `closed_crlf_bom_file_kept`: `"\u{feff}* H\r\nbody\r\n"` with `color: Some("teal")` gives the disk `"\u{feff}:PROPERTIES:\r\n:COLOR:    teal\r\n:END:\r\n* H\r\nbody\r\n"`.
    - `default_removes_drawer`: `":PROPERTIES:\n:ICON: scroll\n:COLOR: red\n:END:\n* H\n"` with `pick_default` (closed) gives the disk `"* H\n"`. With `:ID: x` also present, only the two lines go.
    - `folder_style_written_to_app_data`: `pick_icon("star")` on `proj/` gives:
      - `<data>/folder-styles.json` parsing to `get(root, "proj") == Some(Stored { icon: Some("star"), color: None })`;
      - the root's directory listing (recursive) the same before and after;
      - the row's style set.

      A fresh `Workspace` on the same data dir shows the same style.
    - `refusal_text_words`: `SaveError::Protected("refusing x")` gives `"refusing x"`, and `SaveError::Io("disk full")` gives `"Could not change a.org: disk full"`.
    - `mx_without_tab_says_no_file`.
- [ ] **Step 2:** Run `cargo test -p en-ext` and `cargo test -p en-app --test item_style_write`. Expected: FAIL.
- [ ] **Step 3:** Implement. All disk reads and door writes run on `background_spawn`. The open-file splice is computed and applied in one main-thread turn.
- [ ] **Step 4:** Run `tools/gate.sh` (Expected: `gate: passed`). Then run `tools/gate.sh --full` (Expected: `gate: passed`, with perf, corpus and windows-build in the log).
- [ ] **Step 5:** Commit `feat(app): icon and colour picker; writing through the one door`.
- [ ] **Step 6: Acceptance (the coordinator).**
  - **The Opus review.** One Opus review of the branch, against Review Focus 1–5. Blocking means it breaks behaviour, the tests or the one-door/drawer-only boundary; everything else is a ledgered minor. One fix round if it asks for one.
  - **The Windows check.** File a separate issue, "Windows check: sidebar icons and picker", waiting on the user:
    - `tools/run-windows.sh --build`, then `app --root '\\wsl.localhost\<distro>\home\<user>\org'` on a scratch copy;
    - pick an icon and colour on a file and a folder, in a doom theme and in Shine Light;
    - confirm the glyph and tint on the row and the tab.

    The loop never waits on that issue; the branch lands on its gate and the review.

## Self-review

- **Spec coverage.**
  - Files store `:ICON:` / `:COLOR:` in the drawer (T1, T3), and folders go to app data, keyed by relative path per root (T2, T3).
  - The right-click item and the M-x command are in T3, and the picker with grid, swatches and Default is in T3.
  - The row and the tab show the style (T2). Unset looks as today (T2, decision 3), and unknown values are ignored (T2).
  - Writes are one undo step when open and go through `org_store::save` with the hash check when closed. Lock, lossy and protected files refuse (T3).
  - Changing one file re-indexes only that file (T3, `entry_after_write`), and the theme decides the swatch colours (T2).
  - The goldens come from Emacs 30.2 (T1). Folder moves carry the entry through `retarget` (T2, decision 2).
- **Types across tasks.**
  - T1's `update_file_properties(&Document, &[(&str, Option<&str>)]) -> Result<Vec<Splice>, PropertyError>` is what T3's `style_changes` feeds.
  - T2's `FileEntry.{icon, color}: Option<String>` feeds `style_of`, and T3 asserts on both.
  - T2's `FolderStyles`/`Stored` is what T3 writes.
- **No TBDs.** Two things are left to the goldens, `KEY+` lines and duplicates, and the plan says how each is settled (`KNOWN_DIFFS`, and the user asked if it is a product call).
