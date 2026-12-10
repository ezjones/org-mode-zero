# #296 review 1: Plan 11 batch 1, branch review (Task 11)

Diff: `main...HEAD` on `loop/plan11-export` (HEAD `0fedc1c`, 86 commits, 124 files). Read against CLAUDE.md,
the plan's Global Constraints and Review Focus 1-5, and the points the brief carried over. #357 and #358 had
their own reviews and were not re-reviewed. I read code and tests only: no cargo, no gate, nothing changed
but this file.

Bar: a finding blocks only if it breaks behaviour, breaks tests, or breaks the safety boundary. The boundary
here is the export door and `Expect::Absent`: no unconfirmed replace, no `.org` or source write by export,
nothing executed or fetched, and a Typst world that serves only what it is handed. Everything else is a minor.

## Verdict: APPROVE

I found nothing blocking.

## Blocking findings

None.

## Minors

1. **`create_new` temp: on a collision the cleanup deletes a file that is not ours** (`crates/org-store/src/atomic.rs:61-63`
   and `:71-74`). When `write_synced` fails because the temp path already exists, the error path still runs
   `fs::remove_file(&tmp)`. Where this can happen: a stale temp left by a crashed process whose pid comes back,
   or the Windows exe and a WSL process writing to the same `\\wsl.localhost` folder with the same pid and counter.
   The other writer's temp is then removed, so its `rename` fails. Nothing is lost: the target is never touched,
   that save reports an I/O error and the buffer stays dirty. It is still better than before (the old
   `File::create` would have truncated and shared the temp). Fix: skip the removal when `create_new` itself failed.
   This commit (a5e20de) has no dedicated test, for example a pre-planted temp or symlink at the next temp name.
2. **A temp collision in an `Absent` save gets the wrong message** (`crates/org-store/src/lib.rs:177-183`). `write_new`
   returns `AlreadyExists` for the temp as well as for the target. `publish` then sees the target still absent
   (`OnDisk::Same`) and says "is a link to a missing file". Nothing is written, so only the wording is wrong.
   `write_export` handles the same case correctly (it re-checks and falls back to `Io`).
3. **The echo suffix "N images not found" is inaccurate** (`crates/en-app/src/export_run.rs:358-360`). `not_loaded`
   also counts images refused as "not an image", "too large", "over the total size limit" and network paths, and
   one image reads "1 images". A wording such as "N images not included" would be accurate. The reasons are collected
   (`export_assets.rs:42`) but never shown.
4. **No test covers the Exists race or closing the tab mid-run.** The door's `Exists` result going back to `Confirm`
   (`export_run.rs:338-341`) and `drop_orphan_export` ending a run when its tab closes (`:126-138`) are both correct
   on reading. `tests/it/export_run.rs` covers neither, and nothing tests that cancel is refused once
   `committed` is set.
5. **A hidden bar blocks new exports.** While a run is at `Confirm`, the bar shows only when the active tab is the
   source's editor or reader (`export_run.rs:150`). From any other tab, a new export just says "An export is
   running", and nothing points back to the source tab. The behaviour is correct, but the dead end is easy to miss.
6. **`list()` may be retried on every bullet-like line org-core rejects** (`crates/org-export/src/from_org.rs:730-736`, `895-923`).
   Each such line re-scans its reach and re-parses a piece before falling back to a paragraph. A run of such
   lines is therefore quadratic. The reach scan stops at the first line at or left of the bullet column that is not
   a bullet, so the realistic cost is small. Combined with the measured debug timings (3.5 MB about 2.3 s,
   a 3000-deep list 22.7 s), it is worth a `--full` timing on export, which has no cap. It runs off the UI thread,
   so it never stalls typing.
7. **Past `MAX_DEPTH` (32) a block's delimiters are dropped and its body becomes paragraphs** (`from_org.rs:704`).
   This is the documented choice and keeps "never lose text". Comment-block bodies stay dropped (`:671-672`), so
   nothing private leaks. Noted only so the ledger records that a src block at depth 33 or more is exported as
   prose, not code.
8. **No test puts the caret inside the replaced `#+EXPORT_TEMPLATE` value** (`crates/en-app/src/export_preview.rs:1196-1197`).
   The mapping is right in every case I traced: a caret after the splice is shifted, one inside it is clamped to
   `from`, one at an insert point moves past the new line, and the insert skips the BOM.
9. **One remembered template for every pathless buffer** (`export_preview.rs:263`, `:514`; `export_job.rs:37`). A reader
   on a buffer that has no file and is not a sample takes `<root>/untitled.org` as its source. A gallery pick is
   then remembered under that key, which every such buffer shares, and so does a real `<root>/untitled.org` if one
   exists. Only the default template choice is affected.
10. **`#+begin_export html` is dropped from Markdown** (`crates/org-export/src/markdown.rs:362-365`). Org's md backend
   (derived from html) would keep it. This is safe (less raw output), but it is a difference with no `KNOWN_DIFFS` note.

## What I checked

- **Door** (`org-store/src/export.rs`, `atomic.rs`, `rename.rs`, `lib.rs`):
  - The refusal order: special name and `:`, `.org`/`.org_archive` with trailing `.`/space trimmed, guard, missing
    folder, `symlink_metadata` before any read, non-file and dangling symlink.
  - The canonical name is checked again, and the source by `(dev, ino)` or canonical path.
  - `Never` returns `Exists` from the pre-check. A late `AlreadyExists` from `rename_noreplace` is judged afresh,
    never retried.
  - `IfUnchanged` re-hashes through `verify` in the same call before `write_atomic`. A vanished target is `Changed`.
  - `renameat2(RENAME_NOREPLACE)` falls back to `link`+`unlink`, and Windows uses `MoveFileExW` with flags 0. Both
    refuse an existing target or a dangling link.
  - `Absent` saves go through `write_new`.
- **Export flow** (`en-app/src/export_run.rs`):
  - Only the Replace button builds `IfUnchanged`, from the disk the bar showed. The serial drops stale tasks.
  - `drop_orphan_export` runs before the door call and on every panel sync. `committed` blocks cancel only once
    the door task is spawned. `Exists` from the door goes back to `Confirm` with `committed` cleared.
  - Lossy tabs are refused before the dialog.
- **Assets** (`export_assets.rs`):
  - Foreign UNC paths are refused, both as written and as resolved, before any stat; `wsl.localhost`/`wsl$` and
    `///` count as local.
  - Each image is opened only if its extension is an image's. Type and size come from `metadata` before `open`,
    the read stops one byte past the cap, magic bytes are checked, and there is a 200 MiB total.
- **User templates** (`user_templates.rs`): linked template folders are refused. Every file is checked by
  canonical `starts_with`, links that leave the folder are reported, special files are skipped, and the size sum
  is checked before the first read.
- **Typst world** (`pdf/mod.rs`):
  - It serves only the `HashMap` it is handed, in this order: user files, then `template.typ`, `en.typ`, the
    `assets/` images and `main.typ`, so a user file can never replace a generated one.
  - Package ids are denied, `today` returns `None`, and the compile runs under `catch_unwind` on its own
    16 MiB thread.
  - No `typst::compile` re-export remains in `lib.rs`. The gate's `export-door` greps match the plan.
- **Escaping** (`pdf/markup.rs`): every user string spot-checked reaches Typst through `string_lit` or `esc`: title,
  stem, author, meta, tags, props, anchors, src language and image paths. The language is validated. Raw blocks
  are emitted only in their own backend (HTML; not XHTML, DOCX or Typst).
- **Drop rules and walk** (`from_org.rs`):
  - Dropped line kinds: planning, property and other drawers, comment lines and comment blocks, `CLOCK:`, keyword
    lines (only `#+HTML` is kept).
  - Footnote definitions leave the flow and appear only where they are referenced.
  - COMMENT, exclude-tag, select-tag and ARCHIVE rules: excluded subtrees skip their children; an untagged
    ancestor keeps its heading only; with a select tag the lead text is dropped.
  - Keyword lines are read only from the preamble and the kept sections. Sub-document pieces are re-classified,
    so private lines inside list items and blocks are dropped too.
  - `template_line` takes the last non-empty `#+EXPORT_TEMPLATE`.
- **Heading props**: they reach the flow only through `materialise` for Resume (`ORG`/`LOCATION`/`DATES`) and
  Manuscript (contact keywords), by design.
- **Reader vs export**:
  - The reader's Export passes the shown template and its view. `notice` refuses a reader whose narrowing no longer
    matches its scope.
  - Export rebuilds from an uncapped snapshot through the same `pdf::document` and `assets_of`.
  - Per edit, the reader only restarts the debounce.
  - `pin_template` builds off-thread, re-checks version and narrowing, and applies one splice through
    `OrgEditor::apply`. The value edit preserves CRLF, because `LineInfo.end` excludes the line ending.
  - The export parses with `ws.defaults()` and the reader with `buffer.defaults()`. `defaults_changed` pushes the
    settings into every open editor in the same call, so the two agree.
- **UI thread**: every `org_to_ir`, `pdf::document`, `build` and `assets_of` call in en-app's export, reader,
  thumbnail and pin paths runs inside `background_spawn`.
- **Named tests exist**:
  - Review Focus 1: `new_file_never_replaces`, `refuses_org_targets_and_the_source`, `replace_requires_unchanged_hash`,
    `absent_save_never_replaces`, `new_from_template_creates_once`.
  - Review Focus 2: `private_text_absent_from_every_format` (`org-export/tests/it/formats.rs`),
    `headings_keep_tags_props_and_src`.
  - Review Focus 3: `include_and_setupfile_are_dropped_lines`, `typst_syntax_in_prose_is_literal`,
    `world_serves_only_its_files`, `assets_load_only_images_under_the_caps`, `bad_user_templates_never_default`.
  - Review Focus 4: `stale_generation_dropped`, `scope_capped_at_heading_boundary`, and the `#[ignore]`d
    `typing_with_preview_open_keeps_budget` and `novel_retypeset_time` for `--full`.
  - Review Focus 5: `preview_document_is_the_pdf`, `narrowed_tab_previews_and_exports_subtree`,
    `gallery_lists_kind_and_pick_remembers`.
  - I did not run any of them.
