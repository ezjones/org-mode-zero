# Plan 11 (export and the themed previewer): architect ruling, round 1

Plan: `docs/superpowers/plans/2026-11-22-emacsnext-plan11-export.md` (uncommitted, read on main `8e97e1a`).

Read against:
- `CLAUDE.md`, every plan section;
- the spec's export rows (`docs/superpowers/specs/2026-11-17-emacsnext-design.md` lines 39, 101, 197-204);
- `tools/gate.sh` and `tools/run-windows.sh`;
- `crates/org-store/src/{lib,atomic,rename}.rs` and `crates/org-index/src/protect.rs`;
- plan 8's `fx`/tokens interface and plan 10's `Buffer` split (both land before this plan);
- the ezwrite sources the plan copies (`ezw-core/src/export/{pdf/mod,pdf/markup,pdf/preview,html,epub}.rs`, `ezw-core/fonts/`);
- typst 0.15.1, comemo 0.5.1 and gpui-pre 0.3.11 in the cargo registry.

**Bar.** A finding blocks if following the plan as written would do any of these:
- break existing behaviour or tests;
- break a safety boundary: the one door for user files and the hash check, and this plan's boundary (no unconfirmed replace, no `.org` or source write, nothing written into protected folders under the guard, nothing executed or fetched, prose never read as Typst markup);
- be wrong about the code, so that a task cannot be implemented;
- make a task too big for one implementer in about 30 turns.

Everything else is a numbered minor.

## Verdict: APPROVE WITH CHANGES

The design is right. The two departures from the spec are approved (below). Eleven required edits follow. Each is small, and none changes the architecture. There are 18 minors. The plan's test counts respect the user's "no overtesting" rule (3-5 per task). The required edits add no new tests, only bullets in existing ones.

## Rulings asked for

### (a) Org → IR instead of Org → Markdown → ezwrite's parse: approved

The plan's reasons are correct, and I checked them:
- ezwrite's Markdown → `Node` parse has tables off, and the spec asks for tables.
- A Markdown hub would have to escape every `*`, `_`, `#`, `[`, backtick, `<` and leading `1.` in Org prose and then parse it back. A missed escape silently changes the user's text. With the IR, escaping is done once per output format, at the edge. That is the only place it can be total.
- Keeping ezwrite's `Node { kind, text, children }` shape means the copied renderers change by match arms, not by a rewrite. That keeps the copy honest.

The spec still says "Org → Markdown, then ezwrite's exporters" (line 101 and lines 197-201). Its text should follow the ruling (minor m1).

### (b) The export door `org_store::write_export` plus an `export-door` grep, instead of widening the fs-write allow list: approved, with tightening

This is tighter than widening the list:
- `export.rs` holds only checks. It is not on the fs-write allow list, so the existing grep forbids it from writing anything.
- The bytes still reach disk only in `atomic.rs`.
- A replace still goes through `verify` then `write_atomic` in one synchronous call, exactly as `save` does.

I checked the claimed properties one by one.

- **Never an `.org` file.** This holds for the spelled name and the canonical name of an existing target. A hard link to an `.org` file is harmless: `write_atomic` and `write_new` publish by rename, so they replace the directory entry and never write the linked inode. Two holes remain:
  - Windows strips trailing dots and spaces from a final path component, so a new `notes.org.` is created as `notes.org` (R2).
  - A dangling symlink is never canonicalised (R1).
- **Never the source.** The rule is right (canonical equality, after the `.org` refusal), but it has no test. Every Task 1 test leans on `.org` (R3).
- **Never inside protected folders under the guard.** This holds. `check_not_protected` runs `protect::normalize`, which already resolves symlinks through the deepest existing ancestor. The plan checks the spelled path and the canonical path. `EMACSNEXT_WRITE_GUARD` is read with `std::env::var`, as `rename.rs` and `save` read it.
- **Never replaces without confirmation.** This holds:
  - `write_new` publishes with `rename_noreplace`: Linux `renameat2(RENAME_NOREPLACE)` falling back to a hard link, Windows `MoveFileExW` with flags 0.
  - `Replace::IfUnchanged(disk)` re-hashes in the same call as the write.
  - The gate limits `write_export(` to `export_run.rs`.

  One gap: an existing target that is not a regular file (a FIFO, a device, or a symlink to one) is read whole by `load` in check step 6. A FIFO blocks a pool thread forever, and `/dev/zero` exhausts memory (R1).
- **Nothing executed or fetched.** This holds by construction:
  - ezwrite's `MemWorld` returns `AccessDenied` for every file id but the main source. `Library::default()`'s `read`, `json`, `image`, `plugin` and `@preview` imports all go through `World::source`/`World::file`.
  - `today` returns `None`.
  - Fonts come only from the embedded book.
  - typst 0.15.1 has no network code. Package download lives in `typst-kit`, which the plan does not use.
  - No Babel runs, `#+INCLUDE`/`#+SETUPFILE`/`#+BIND`/`#+MACRO` are dropped, and `elisp:`/`shell:` links become text.

  The weak points are the gate grep, which `use std::{fs, io}` passes (R4), and escaping. ezwrite's `esc` does not escape `.`, so a line starting `12. ` after a newline is a Typst numbered list. The plan also adds new user strings that ezwrite never emitted: the src language, `#+LANGUAGE`, and `CUSTOM_ID`/`ID` as anchors and labels (R5).

### The Typst build check: move it to the start of Task 2

Task 7 Step 1 is a defensible place for it:
- Tasks 1-6 do not use Typst.
- ezwrite's `loop/native-windows` already builds the same four `=0.15.1` crates with GPUI on Windows msvc (they are in the registry).
- The plan checked that the lock resolves.

But Task 7 is too big as written (R10). Moving the check out is the cheapest cut. At the start of Task 2, where the crate is created, it also protects the Typst-derived `ThemeSpec` (Task 5) and the whole previewer before anything is built on them. It must measure what will actually hurt: the test binaries, not the exe. en-app has 78 integration test binaries, and every one that links a `Workspace` will link Typst. The shared target is already 124 GB, and the user's memory notes say the disk fills fast.

### Windows build, binary size, compile time

- **Windows.** typst, typst-pdf, typst-render (tiny-skia) and typst-layout are pure Rust. ezwrite builds them for msvc. `run-windows.sh --build` compiles with `-D warnings`, but cargo caps lints for registry dependencies, so warnings in dependencies do not fail it. Low risk.
- **Size.** The Windows `en-app.exe` is 35 MB today. Expect roughly +20-30 MB: Typst with `typst-assets` (hyphenation, ICU data, syntaxes) plus 2.8 MB of fonts. That is acceptable for a desktop app. Record it (R10).
- **Compile time.** Clean builds grow by a few minutes. `[profile.dev.package."*"] opt-level = 3` makes Typst's first dev build slow but keeps tests fast. The recurring cost is linking Typst into each en-app test binary (R10 measures it).

### Font licences

The three families are OFL 1.1, with their texts in ezwrite's `fonts/`:
- EB Garamond;
- IBM Plex Mono (Reserved Font Name "Plex");
- Atkinson Hyperlegible (Braille Institute, OFL 1.1).

The fonts are unmodified, and subsetting them into a PDF is permitted, so the RFN is fine. But `run-windows.sh` copies only `crates/en-app/licenses/*` next to the exe, while the plan puts the OFL texts in `crates/org-export/fonts/` and Typst's licence in `crates/org-export/licenses/`. Neither would ship. OFL condition 2 requires the licence to travel with the font (R9). Typst's transitive data licences are minor m6.

### The previewer's per-keystroke work

The UI thread side is right: a debounce restart per edit, generations, visible-page rendering, a 24-image cache and `drop_image`. Four things are missing.
- **The background pool fills.** A synchronous Typst compile is not cancelled when its `Task` is dropped. Three compiles start per debounce. A writer who pauses every 500 ms on a 300 KB scope stacks compiles on the same `background_spawn` pool that saves run on (`saving.rs:141`). The 16 ms budget test measures only the UI thread, so it would not see a delayed autosave (R7).
- **comemo's global memo cache grows without bound.** Every recompile adds to it, and only `comemo::evict` frees it. `typst-cli`'s watch mode calls it after each compile. ezwrite compiles once per print preview and never calls it, so it never hit this. A live preview over a writing session would (R6).
- **A Typst panic is not guarded.** gpui-pre-linux's dispatcher threads run runnables with no `catch_unwind`. A panic would kill a pool worker, and the preview's task would never land (R6).
- **Plan 10 changes what the preview binds to.** After plan 10, `OrgEditor` is a view over a shared `Buffer`. The plan's `WeakEntity<OrgEditor>`, `EditorEvent::Edited` and `text()`/`version()`/`path()` without `cx` are pre-plan-10. A stored `Scope::Subtree(index)` also goes stale as soon as a heading is added above it, and the preview would then show and export a different subtree (R8).

## Required edits

1. **Door: only regular files, and no dangling symlink (Task 1). Clauses: safety boundary and unimplementable.**
   - Existence is tested with `symlink_metadata`.
   - An existing target whose `metadata` is not `is_file()` (a directory, FIFO, socket or device, or a symlink to one) is `NotAFile`. This is checked before any read.
   - A symlink whose target cannot be canonicalised (dangling) is `NotAFile`. Its link text may name an `.org` file, and `Exists(Disk)` cannot be built for it.
   - Rename the variant's doc to "not a regular file". Add the dangling and FIFO cases (Unix) as bullets of `refuses_missing_folder_special_names_and_guard`.
2. **Door: names the OS rewrites (Task 1). Clause: safety boundary (a new `.org` file on Windows).**
   - The `.org`/`.org_archive` test runs on the file name with trailing `.` and ` ` stripped.
   - A name containing `:` is `SpecialName` (an NTFS alternate stream: `out.html:x.org`).
   - Both apply on every platform, so the Linux tests cover them. Add `notes.org.` and `notes.org ` → `OrgTarget` to `refuses_org_target_and_symlink_to_org`.
3. **Door: test "never the source" (Task 1). Clause: safety boundary untested.** Add a bullet to `refuses_org_target_and_symlink_to_org` (rename it `refuses_org_targets_and_the_source`): with source `notes.txt`, the target `notes.txt`, and (Unix) a symlink `out.html` → `notes.txt`, both give `SameAsSource`, and `notes.txt` is unchanged.
4. **Gate: make the `export-door` grep as tight as the plan claims (Task 1 Step 4). Clause: safety boundary.**
   - Over `crates/org-export/src`, the pattern is `std::process|Command::new|std::fs|\bfs::|std::\{[^}]*\bfs\b|std::net|File::open|read_to_string|typst_kit`.
   - Also `! grep -qE 'typst-kit|ureq|reqwest' crates/org-export/Cargo.toml`.
   - As written, `use std::{fs, io}; fs::read(..)` passes the grep.
5. **Escaping covers every user string, not only prose (Tasks 5 and 7). Clause: safety boundary (prose or metadata read as markup).**
   - **Typst `esc`.** At the start of a line (after `\n` or at the start of a text run that begins a line), a run of ASCII digits followed by `.` is written with the `.` escaped (`12\. `). Otherwise a verse line or soft-broken line `1. x` becomes a Typst enum.
   - **Title and author** in the preamble go through `esc` (in content) or `string_lit` (in arguments).
   - **The src-block language** reaches Typst only as `lang: string_lit(..)` and HTML only escaped (`class="language-…"` through `escape_html` with `"` escaped). It cannot be a raw token: `x")#read("/etc/passwd` has no spaces.
   - **`#+LANGUAGE`** is used only if it matches `^[A-Za-z]{2,8}(-[A-Za-z0-9]{1,8})*$`, else `en`. It feeds Typst `set text(lang:)`, HTML `lang=`, XHTML `xml:lang` and the OPF `dc:language`.
   - **Anchors** (`CUSTOM_ID`, `ID`, `h-<n>`) go into HTML `id`/`href` escaped. In Typst they are `label(string_lit(..))`, never `<…>` markup.
   - **Tests.** Add to `typst_syntax_in_prose_is_literal`: a verse line `1. x` stays literal, and a src block with language `x")#read("/etc/passwd` compiles with `#read` absent from any error. Add to `html_escapes_and_renders_tables`: that language and a `CUSTOM_ID` of `a"><b` are escaped.
6. **Typst robustness (Task 7). Clause: behaviour (an unbounded leak or a lost pool thread in a long session).**
   - `pdf::document`, `render_page` and `to_pdf` each run inside `catch_unwind` and return `Err("Typst failed: …")` on a panic. Use the same `guarded` pattern as orgize. The workspace profile is unwind, so this works.
   - The previewer calls `typst::comemo::evict(10)` after each compile lands, as typst-cli's watch mode does (typst re-exports `comemo`).
   - State in Task 7 that `build(.., Pdf, ..)` is guarded too. Export from the command must not hang the run's state machine.
7. **Bounded background work (Task 10b). Clause: behaviour (saves and loads share the pool).**
   - At most one Typst compile per preview is in flight. The chosen look compiles first and the other two serially after it. A debounce that fires during a compile replaces the one queued snapshot, so the newest wins and at most one waits.
   - Page rasters are coalesced the same way: at most one raster task per column, which then takes the next missing visible page.
   - Add to `edit_recompiles_once_after_debounce`: with a compile held in flight (a test seam), three debounces start no second compile, and exactly one runs after it, on the newest text.
8. **Bind to plan 10's interfaces, and never hold a stale subtree index (Tasks 8, 9, 10b). Clauses: unimplementable as written after plan 10, and behaviour (the wrong subtree is previewed and exported).**
   - Task 8 consumes plan 10's `OrgEditor::{text(cx), version(cx), path(cx), buffer()}` and the buffer's `FileState` (keyed by path).
   - `ExportPreview` holds `buffer: WeakEntity<Buffer>` and `view: WeakEntity<OrgEditor>`, the view it was opened from. It observes the buffer, so edits from any view of the file reach the debounce.
   - "Source closed" means the buffer is gone.
   - Each snapshot re-reads the scope from the view's current `narrowed_heading(cx)`, never from a headline index stored at open. If the view is gone, or its narrowing no longer matches the scope's kind (it was narrowed and now is not, or the reverse), the header says "Narrowing changed: reopen the preview", and Export is disabled.
   - Add to `narrowed_tab_previews_and_exports_subtree`: insert a heading above `** Two`, and the landed preview still holds `** Two`'s words and not the inserted heading's.
9. **Licences ship (Tasks 7 and 11). Clause: behaviour (release notices; OFL condition 2).** Put `OFL-EBGaramond.txt`, `OFL-IBMPlexMono.txt`, `OFL-AtkinsonHyperlegible.txt` and `typst-Apache-2.0.txt` in `crates/en-app/licenses/`, where `run-windows.sh` already copies from and where `Geist-OFL.txt` lives. The other option is to make `run-windows.sh` also copy `crates/org-export/licenses/*`. Pick one and say it in Task 7's Files.
10. **Trim Task 7 (clause: over 30 turns), and move the build check up.** As written, Task 7 has:
    - four `typst*` crates;
    - three copied modules plus table, verse and terms markup;
    - three preambles;
    - four tests;
    - a perf test with `docs/perf.md`;
    - two Windows release builds.

    With R5 and R6 added, that is over 30 turns. Make two cuts.
    - **Task 2 Step 0: build check.**
      - Create `crates/org-export/Cargo.toml` with all its dependencies (the four typst crates, `crc32fast`, `orgize`) and an empty `lib.rs` that names one Typst item.
      - Run `cargo build -p org-export`, `tools/run-windows.sh --build` and `cargo test --workspace --no-run`.
      - Record in the report: the release `en-app` size (Linux and Windows) before and after, the growth of `CARGO_TARGET_DIR`, and the wall time of `--no-run` before and after.
      - On failure, stop for a ruling as Task 7 Step 1 says now. Task 7 Step 1 becomes "uncomment the PDF module".
    - **Move `pdf_compile_budget` (Step 5) to Task 11**, beside the other timings, and measure it at the preview cap (see m4).
11. **Split Task 10b (clause: over 30 turns).** As written, 10b has:
    - a new `TabContent` variant, with arms in `dock`, `workspace` and `commands`;
    - a header with chips and bars;
    - three `uniform_list` columns of images;
    - the compile pipeline with debounce;
    - per-page rasterising with the cache and `drop_image`;
    - two motion effects;
    - five tests, one of them the release budget run.

    Split it.
    - **Task 10b, the tab and compile.**
      - `TabContent::Preview`, open and focus;
      - header text, the debounce, the R7 serial compile, the R8 binding;
      - error and "Source closed" states, and close.
      - Tests: `opens_three_looks_with_page_text`, `edit_recompiles_once_after_debounce`, `narrowed_tab_previews_and_exports_subtree`.
    - **Task 10c, the pages.**
      - `visible_pages` rasterising, the cache and `drop_image`;
      - `fit_scale`, `columns` and the switcher at narrow widths;
      - `drop_in` and `GLIDE`.
      - Tests: `close_drops_everything` and `typing_with_preview_open_keeps_budget`.

## Minors

1. **Spec text.** Update the spec's export rows (lines 101 and 197-201) to say Org → IR → each format, citing this ruling. Do it in Task 1 Step 5 with the CLAUDE.md section.
2. **CLAUDE.md plan 5 line.** "renames only in `org_store::move_file`" should say that `atomic.rs` also publishes `write_new`'s own temp file through `rename_noreplace`, just as `write_atomic` publishes its temp through `fs::rename`. It is not a user-file rename.
3. **`SameAsSource` as file identity.** Compare file identity, not canonical strings: `(dev, ino)` on Unix, and the canonical path on Windows, where `canonicalize` returns the stored case. macOS `realpath` does not fold case. Document in `export.rs` that hard links are safe because publishing is a rename.
4. **Budget and cap mismatch.** `pdf_compile_budget` measures 100 KB, the cap is 300 KB, and the visual check expects pages within "about a second". Measure at `PREVIEW_MAX_BYTES`. If that misses 1,500 ms, lower the cap rather than the budget.
5. **Raw HTML in EPUB.** `Raw("html")` and `#+HTML:` are dropped in `to_html_fragment(xhtml: true)`, so EPUB stays well formed. Say so in Task 6. Also list `#+HTML:` as the one keyword line that is not dropped in the Global Constraints' "dropped keyword lines" bullet.
6. **Typst's transitive data licences** (`typst-assets` hyphenation patterns, Unicode/ICU data, syntax definitions): ship a generated third-party list (`cargo about`) or note it as later work.
7. **Linux `link_then_unlink` fallback.** It fails on filesystems without hard links (exFAT or FAT USB sticks, some network shares). The echo should say "This drive cannot publish a new file safely" instead of a raw errno.
8. **Windows sharing violation.** On Windows, replacing a PDF or DOCX that is open in Acrobat or Word fails the rename with a sharing violation. The echo should say "`x.pdf` is open in another app; close it and export again", not an OS error.
9. **Typst shorthands.** `"`, `'`, `...` and `--` (if `-` were unescaped) become typographic forms in Typst. The plan's fixed options include `':nil` (straight quotes). Either escape `"` and `'` and the `...` run in `esc`, or record the difference in `KNOWN_DIFFS`.
10. **Pass the checked canonical path to the writer.** `write_export` should hand the canonical target it checked to `write_atomic`/`write_new`, rather than letting `write_atomic` canonicalise again. This closes the gap between the check and the write for a symlink retargeted at that moment. The hash check already makes the gap tiny.
11. **Mode of a new file.** `write_new` creates the file with the umask's mode, so exporting a `0600` Org file gives a `0644` output. Consider giving the new file the source's mode on Unix. Org does not, so this is a product call at most.
12. **Hashing a huge existing target.** `check_export_target` hashes an existing target by reading it whole (`load`). A multi-GB file picked by mistake is slow. Streaming the hash, or a size cap with a plain "exists" bar, is later work.
13. **Task 4a sizing.** It holds a derived backend of about 25 transcoders, the driver, 15 fixtures, `dump.rs` and the harness. If the brief writer's count goes past 30 turns, move `dump.rs` and `tests/golden.rs` into 4b. Likewise, if 4b's first-diff list is long, allow a 4c rather than one oversized round.
14. **Untitled buffers.** `start_dir` for an untitled buffer is undefined (there is no source parent). Say it is the index root, else the home folder.
15. **The parse runs off the UI thread.** Task 10b's "bump, snapshot, then on `background_spawn`" should say that `Document::parse` of the snapshot runs on the background task too. Only the text copy happens on the UI thread.
16. **Export from the preview** runs Task 9's flow, which rebuilds from a fresh, uncapped snapshot. Review Focus 5's "equals the document the preview showed" holds only when the preview is current and uncapped. Say so, so the reviewer does not read it as "write the preview's compiled document".
17. **Deep nesting.** `stacker` guards Typst's eval recursion but not every layout path, and a stack overflow is not caught by `catch_unwind`. Consider running each compile on a thread with a 16 MB stack inside the background task.
18. **Wording.** Change "The four fonts" (Source section) to "the three families (12 TTFs)".

## Not ruled on

The plan's 8 "Questions for the user". None of their defaults is unsafe. Question 5's default (no refusal of `~/org` in production, only `.org` targets and the source) is safe with R1-R3 applied, because the index ignores everything that is not `.org`.
