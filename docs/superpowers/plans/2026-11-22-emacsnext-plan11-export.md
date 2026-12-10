# emacsnext Plan 11 — Export and the themed export previewer — Implementation Plan

Loop label / slug: `plan11-export`. High-risk: it adds a writer (a new output file the user picks, possibly replacing one), and it parses the user's whole file into a tree handed to a typesetter. One Opus review of the branch before it lands (Task 11). Built after plan 8 (motion) and plan 10 (panes), before plan 9 (rich views) (user, 2026-11-22).

Architect: architect-1 APPROVE WITH CHANGES (2026-11-22), required edits 1-11 applied. Ruling: `docs/superpowers/reviews/plan11-export/architect-1.md`. Amendment 1: architect-2 APPROVE WITH CHANGES (2026-11-26), required edits 1-9 applied. Ruling: `docs/superpowers/reviews/plan11-export/architect-2.md`.

**Amendment 1 (2026-11-26): templates and the reader.** The user approved `docs/superpowers/specs/2026-11-25-emacsnext-export-templates-design.md`. The fixed three looks become a template registry: about a dozen built-ins, plus user templates in app data. The three-column previewer becomes the reader, a full-window view of the real pages in one template, with a contents panel, a gallery, zoom, a remembered place, jump back, and live whole-book updates. Footnotes, a TOC, images, captions, title pages and scene breaks join the IR and the formats. Every template ships a commented sample document, and there are Help › Sample Documents and File › New from Template. Tasks 1-4a are done (#283-#286) and unchanged. Tasks 4b-11 are edited in place, and Tasks 4c, 5b, 6b, 7b-7d, 10d-10h and 12-15 are new. Batch 1 lands at Task 11 (Opus review). Batch 2 (Tasks 12-15) continues on the same branch and lands on its gate. The #287 rulings are under Builder's calls. Where this amendment and the original text disagree, the amended task text wins.

**Before Task 4b runs:**
1. Merge `main` into `loop/plan11-export`.
2. Remove `waiting-on-you` from #287.
3. Retitle #288-#296 to the amended headings and update their bodies' section names.
4. Create the new issues in exactly this order, so ties on the task integer sort by issue number: 4c, 5b, 6b, 7b, 7c, 7d, 10d, 10e, 10f, 10g, 10h, 12, 13, 14, 15.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal (amended):** Write documents in Org and export them as excellent PDFs (and Markdown, HTML, DOCX, EPUB) from a library of templates. First read the result in the reader: a tab showing the real typeset pages of the current file or narrowed subtree in its template. The reader updates a few seconds after typing stops, without blocking typing. *(Original goal, superseded:)* Export the current file or the narrowed subtree to Markdown, HTML, PDF, Word (DOCX) and EPUB, after a previewer tab has shown it in three looks side by side (Manuscript, Academic, Blog). The previewer updates as you type, without blocking typing. The output is a new file the user picks, written through one door. That door never writes an `.org` file or the source, and never replaces a file without the user confirming. Nothing is executed: no Babel, no `elisp:` or `shell:` links, no `#+INCLUDE`.

**Architecture:**
- **`crates/org-export`** is a new crate with no GPUI.
  - `ir.rs`: the intermediate representation. It is ezwrite's `html::Node { kind, text, children }`, with `Kind` widened: tables, underline, verse, description terms, raw export blocks, link kinds, and `Heading(usize)`.
  - `from_org.rs` and `inline.rs`: Org → IR. Block structure comes from our own scanner (`org_core::Document` and `org_view::lines::classify`). orgize finds inline objects in each paragraph, item, cell and title chunk, as plan 2 does.
  - The renderers each take the IR: `markdown.rs` (new), `html.rs`, `docx.rs`, `epub.rs`, `zip.rs`, and `pdf/` (Typst). Apart from `markdown.rs`, they are copied from ezwrite and adapted.
  - `theme.rs`: the three looks as one token set. Typst preambles, HTML/EPUB CSS and DOCX styles are all derived from it.
- **`crates/org-store/src/export.rs`** is the export door, `org_store::write_export`. It holds the policy and refusals. The bytes reach disk in `atomic.rs`: the new `write_new` (temp file, fsync, no-replace rename through `rename::rename_noreplace`), or the existing `write_atomic` after the user confirmed replacing.
- **`crates/en-app`**:
  - `export_job.rs` (pure): what a tab exports, the scope, the suggested name and the start folder.
  - `export_run.rs`: the flow. Build off the UI thread, pick a path, confirm a replace, write through the door, echo.
  - `export_preview_model.rs` (pure): generations, the page cache, debounce and the scope cap.
  - `export_preview.rs`: the tab. `TabContent::Preview`, three columns of Typst-rendered pages.
- **How the previewer shows rendered output.** GPUI cannot embed a browser, so the previewer shows Typst pages rasterised by `typst-render` and drawn as `RenderImage`s. ezwrite's native print preview already does this (`ezw-core/src/export/pdf/preview.rs`, `ezw-desktop/src/print_preview.rs`, `overlays/print.rs`). The pages are the same compiled document the PDF export writes, so the preview cannot disagree with a PDF.
  - HTML, DOCX and EPUB take the same theme tokens (fonts, size, spacing, indent, justification), so the preview shows their look, not their exact layout. The tab says so in one line.
  - A native GPUI renderer of the IR, with themes as style sets, was rejected. It would be a sixth renderer that drifts from every output, it would need its own tables, lists and wrapping, and it would never match the PDF.

**Tech Stack:**
- Rust 1.99 (edition 2024), `gpui-kit =0.9.0` (GPUI from `gpui-pre =0.3.11`), and the plan 1-10 crates.
- New dependencies, all in `org-export` unless noted:
  - `typst`, `typst-pdf`, `typst-layout`, `typst-render`, all `=0.15.1` (Apache-2.0, ezwrite's pins);
  - `crc32fast = "1"` (zip);
  - `orgize =0.10.0-alpha.10` (already in the lock);
  - `image` in en-app, at the version gpui-pre already pulls (`0.25.10` in `Cargo.lock`), to build `RenderImage` frames.
- Dev-only: `roxmltree = "0.20"` (XHTML/DOCX well-formedness) and `pulldown-cmark = "0.13"` (the Markdown round-trip test only).
- Fonts: ezwrite's EB Garamond, IBM Plex Mono and Atkinson Hyperlegible (OFL), with their OFL texts.
- Emacs 30.2 (`/usr/bin/emacs`, Org 9.7.11) runs only in `tools/org-golden-export.sh`. Tests and the gate never need it.

**Spec:**
- `docs/superpowers/specs/2026-11-17-emacsnext-design.md`, which this plan argues from:
  - "Export": Org → ezwrite's exporters; drawers, `#+` keyword lines and COMMENT subtrees are dropped; footnotes are later work; the whole file or the narrowed subtree;
  - the `org-export` crate row (no GPUI);
  - "Phase order after v1" item 5 (Babel execution is later, so it is never run here).
- `docs/superpowers/specs/2026-11-25-emacsnext-export-templates-design.md` (amendment 1: templates, the reader, sample documents; approved by the user 2026-11-26).
- Roadmap row "10. Export (was plan 6)".
- `docs/superpowers/specs/2026-11-21-emacsnext-user-requests.md` section 5: "Export previewer with themes before exporting (Ulysses: manuscript, academic, blog looks side by side)".

**Source (copy and adapt; ezwrite is never changed):** ezwrite worktree `~/gitrepos/ezwrite/.worktrees/native-windows`, branch `loop/native-windows`, commit `31a6126`, under `native/crates/ezw-core/src/export/`:
- `html.rs` (345 lines), `docx.rs` (240), `epub.rs` (174), `zip.rs` (82);
- `pdf/{mod,designs,markup,preview}.rs` (150 + 133 + 167 + 119);
- `markdown.rs` (`suggested_name` only).

Also, from `native/crates/ezw-desktop/src/`, the pure `print_preview.rs` (`Serial`, `accept`, `fit_scale`, `PageCache`) and the patterns of `overlays/print.rs` and `overlays/export.rs`. ezwrite has no licence file; it is the user's own code. The three font families (12 TTFs) and OFL texts come from `native/crates/ezw-core/fonts/`.

Not copied:
- `order.rs` (the board's chapters);
- `Book`, `Board` and `look::read_design`;
- the Markdown → `Node` parse in `html.rs` (`parse`, `strip_marker`, the pulldown-cmark dependency). The IR comes from Org instead.

## What ezwrite offers (found 2026-11-22)

| Format | ezwrite module | How | Usable here |
|---|---|---|---|
| Markdown | `export/markdown.rs` | Joins the sheets' Markdown text; there is no tree → Markdown renderer | Only `suggested_name`. The IR → Markdown renderer is new (Task 5b) |
| HTML | `export/html.rs` | pulldown-cmark → `Node` → a self-contained page with inline CSS. Tables are off (a pipe table is a paragraph) | Yes: the `Node`/`Kind`, `escape_html` and `render` parts. Tables are added |
| DOCX | `export/docx.rs` | `Node` → WordprocessingML paragraphs and runs, manuscript styles, zipped | Yes. Tables are added, styles come from the theme |
| EPUB | `export/epub.rs` | One XHTML per chapter, nav, OPF, store-only zip | Yes. Chapters are relative level-1 headings |
| PDF | `export/pdf/` | `Node` → escaped Typst markup → typst 0.15.1 in memory. Fonts are embedded; no file, network or clock access. Three designs (Book, Manuscript, LargePrint) | Yes, with the designs replaced by the three themes. Tables are added |
| Preview | `pdf/preview.rs`, desktop `print_preview.rs`, `overlays/print.rs` | A compiled `Document`, `render_page(i, px_per_pt)` → RGBA, `RenderImage`, a serial, a page cache, visible-page rendering | Yes: it is the previewer's engine |

Every format has a Rust exporter, so nothing is JS/Tauri-only and all five are in scope.

## Builder's calls (decided here; the user can override)

- **The IR is the hub, not a Markdown string.** This departs from the spec's wording ("Org → Markdown, then ezwrite's exporters"). Writing Org out as Markdown and parsing it back would mean escaping every `*`, `_`, `#`, `[`, backtick, `<` and leading `1.` in Org prose. A miss changes the user's text. Also, ezwrite's Markdown parse has tables off, and tables are in the spec. So Org → IR → each format, and Markdown is one of those formats.
- **The IR keeps ezwrite's `Node` shape.** The copied renderers change by match arms, not by a rewrite. `Heading(u8)` becomes `Heading(usize)` (no depth cap). The level is clamped to 6 only where a format has six levels (HTML, Markdown, DOCX).
- **Org's export semantics are the reference.** The goldens come from Emacs 30.2 running a tiny derived backend that dumps Org's pruned export tree. Our IR dumps in the same format, so what Org keeps or drops is checked, not guessed. We do not byte-compare against ox-md (Org 9.7's ox-md writes HTML for tables and footnotes).
- **Fixed export options in v1.** These equal the golden script's options, and `#+OPTIONS:` is not read (Question 4):
  - `todo:nil pri:nil tags:nil stat:nil p:nil d:nil prop:nil c:nil toc:nil num:nil ^:nil e:nil -:nil ':nil f:t <:t *:t H:1000 arch:headline`;
  - `#+TITLE`, `#+AUTHOR`, `#+LANGUAGE`, `#+EXCLUDE_TAGS` and `#+SELECT_TAGS` are read; Org's defaults are `noexport` and `export`.
- **Subtree scope is Org's subtree export** (`C-c C-e C-s`):
  - the heading's title (or its `EXPORT_TITLE` property) is the document title;
  - its section and children are exported, levels relative to it.
  - A narrowed editor exports its narrow root this way.
- **Unsaved edits are included.** The snapshot is the buffer text, as Org exports the buffer (Question 6).
- **Raw export blocks:**
  - `#+BEGIN_EXPORT html` and `#+HTML:` reach HTML only;
  - `#+BEGIN_EXPORT markdown`/`md` reaches Markdown only;
  - every other backend's block is dropped. This is Org's behaviour.
- **Images (amended):** `[[file:x.png]]` (no description, image extension) is an `Image`.
  - HTML and Markdown write a reference.
  - PDF, DOCX and EPUB embed the image when its bytes are in `Assets`, else they write the alt text.
  - `org-export` still reads no file. `en-app/src/export_assets.rs` reads the images off the UI thread, under these rules:
    - resolved relative to the source;
    - PNG/JPEG/SVG/GIF only;
    - 20 MiB per image and 200 MiB in all.
  - It hands them in as bytes. The Typst world serves them as `assets/<n>.<ext>` and nothing else.
- **The #287 rulings (amendment 1):**
  1. With a select tag in use, the text before the first heading is dropped, as Org does.
  2. An untagged ancestor of a selected subtree keeps its heading only, not its body (`KNOWN_DIFFS`, privacy).
  3. Heading levels are Org's relative levels: level − the smallest exported heading level + 1.
  4. With no `#+TITLE` the title is empty, as Org does. The templates then print no title block, and the file stem names the file and the PDF metadata. *(Claude's call; the user can override.)*
  5. A subtree's title stays plain text (`KNOWN_DIFFS`).

  Task 3's notes are bugs in ours, and Emacs wins.
- **Templates are data, not code paths (amendment 1).**
  - A `Template` is an id, a label, a `DocKind`, its formats, its tokens and a Typst source written against API v1. API v1 is a fixed set of hooks with defaults, in `org-export/typst/en.typ`.
  - Built-ins live in `org-export/typst/` and `org-export/samples/` (`include_str!`).
  - User templates are folders `<app data>/templates/<id>/`. `en-app/src/user_templates.rs` reads them and hands them in as bytes. `@preview` packages are never resolved.
  - The old `Theme { Manuscript, Academic, Blog }` is gone: Academic is now Report, Blog is now Article, and Manuscript is now the Plain manuscript (mono).
- **Links:**
  - `http(s)`/`mailto` become a link with its href;
  - `file:x.org` becomes `x.<ext>` in HTML and Markdown (Org's behaviour) and stays a plain path elsewhere;
  - `*Heading`, `#custom-id` and `id:` become an in-document anchor when the target is in the export, otherwise their description text;
  - `elisp:`, `shell:`, `help:` and unknown types become description text only, never an href.
- **Footnotes (amended)** are real notes:
  - in PDF, Typst `footnote`;
  - in DOCX, Word footnotes;
  - in EPUB, endnotes;
  - in HTML and Markdown, linked notes.

  A definition is looked up anywhere in the document, as Org does. Only references in exported text produce notes, so a definition referenced only from excluded text never appears (`SECRETFOOTNOTE`).
- **`#+OPTIONS:` (amended):** only `toc:` is read; the rest stays fixed as below.
- **EPUB chapters** start at each relative level-1 heading; text before the first heading is its own opening chapter (Question 7).
- **The previewer (the reader, amended) is a tab** (`TabContent::Preview`), bound to one source editor and scope. It does not depend on plan 10's pane interfaces; showing it in the other pane is plan 10's ordinary "move tab to other pane".
- **The overwrite confirm is ours, not the OS dialog's.** Some Linux file pickers do not ask. When the picked path exists, the tab shows a bar: "`name.pdf` exists. Replace it?". The write then requires the file to still have the hash seen when the bar was raised (Question 3).

## Questions for the user

Answered (user, 2026-11-22): all defaults, as written below.

Each has a recommended answer; the plan is written to it.

1. **Formats in v1.** *Recommend:* all five (Markdown, HTML, PDF, Word, EPUB), since ezwrite has all of them in Rust. A smaller v1 would be Markdown, HTML and PDF: it drops `docx.rs`, `epub.rs` and `zip.rs` (about a third of Task 6).
2. **The three looks:**
   - **Manuscript:** ezwrite's manuscript. Letter, 1 in margins, IBM Plex Mono 12 pt, double spaced, 2 em indent, ragged.
   - **Academic:** A4, 2.5 cm margins, EB Garamond 11 pt, 1.5 line pitch, justified, 1.5 em indent, numbered headings (1, 1.1), centred title and author block, page numbers.
   - **Blog:** 7 × 10 in pages with no page numbers, 0.6 in margins, Atkinson Hyperlegible 12.5 pt, 1.6 line pitch, ragged, no indent, 0.9 em paragraph gap, left headings in the accent colour `#2f5d8a`.

   *Recommend:* these. They are names and numbers in `theme.rs`, so retuning touches one file. Also: should ezwrite's Book design be a fourth look? *Recommend:* no, three side by side fit a 1,440 px window.
3. **Overwrite confirm.** *Recommend:* our own bar every time an existing file is picked, even where the OS dialog already asked (Windows shows two prompts). The alternative is to trust the OS dialog on Windows and macOS and confirm only on Linux.
4. **Org export options.** *Recommend:* the fixed set under Builder's calls: no TODO keywords, tags, priorities, cookies, planning, drawers or clocks; no TOC or numbering (Academic numbers headings through its style, not Org's `num:`). `#+OPTIONS:` is ignored and listed in `KNOWN_DIFFS`. Reading `#+OPTIONS:` is a later task.
5. **Where output goes by default.**
   - *Recommend:* the save dialog opens in the folder this source file last exported to (remembered in app data), else the source file's own folder, as Org writes `file.html` next to `file.org`. That means the app writes inside the user's Org folder only when the user picks it.
   - Under `EMACSNEXT_WRITE_GUARD=1` the protected folders are always refused.
   - Should production refuse `~/org` too? *Recommend:* no; only `.org` targets and the source are refused there.
6. **Unsaved edits and non-UTF-8 tabs.** *Recommend:* export the buffer as shown, unsaved edits included. Refuse a lossy (non-UTF-8) tab with "Not UTF-8: export is off for this file", rather than export U+FFFD replacements.
7. **EPUB chapters.** *Recommend:* one chapter per relative level-1 heading.
8. **The preview cap.** *(Amended: the cap is 1,000,000 bytes, so a 150k-word novel previews whole; the bar is only a guard.)* *Recommend:* the preview compiles at most `PREVIEW_MAX_BYTES` (300,000) source bytes of the scope, cut at the last top-level heading boundary before the cap, with a bar: "Preview shows the first 41 of 120 sections; Export writes all of it." Export itself has no cap.

## Global Constraints

Plans 1-10's constraints stay binding: CLAUDE.md "Rules" and every plan section. Restated and added:

- **One door for export output.**
  - Export bytes reach disk only through `org_store::write_export` (`crates/org-store/src/export.rs`). Its bytes go through `atomic.rs`: `write_new` for a new file, `write_atomic` only for a replace the user confirmed.
  - No new file joins the gate's fs-write allow list. It stays exactly `org-index/src/cache.rs`, `en-app/src/app_data.rs`, `org-store/src/atomic.rs`, `org-store/src/rename.rs`.
  - The gate gains an `export-door` grep (Task 1): `write_export(` appears only in `crates/org-store/src/export.rs`, `crates/org-store/tests/it/export.rs` and `crates/en-app/src/export_run.rs`, and `write_new(` only in `atomic.rs`, `export.rs` and `lib.rs` (`save` with `Expect::Absent`, Task 10g; the gate's pattern is widened then).
  - CLAUDE.md's writer list names the door.
- **What the door refuses.** Each refusal returns its own `ExportWriteError` variant and writes nothing:
  - a target whose file name ends `.org` or `.org_archive` (ASCII case-insensitive), tested on the file name with trailing `.` and ` ` stripped (Windows rewrites `notes.org.` to `notes.org`), on the spelled path and on the canonical path (a symlink `out.html` → `x.org` is refused);
  - the source file itself (file identity: `(dev, ino)` on Unix, the canonical path on Windows; hard links are safe because publishing is a rename);
  - anything that is not a regular file: a directory, FIFO, socket or device, or a symlink to one, and a dangling symlink (`NotAFile`, decided with `symlink_metadata` before any read);
  - a name the index or Emacs treats specially (starts `.#`, starts and ends `#`, ends `~` or `.emacsnext-tmp`) or containing `:` (an NTFS alternate stream such as `out.html:x.org`); both apply on every platform;
  - a missing parent folder (no folder is ever created);
  - under `EMACSNEXT_WRITE_GUARD=1` (read with `std::env::var` at run time), any path `check_not_protected(path, &[])` refuses.
- **No silent replace.**
  - A new file is published with an OS no-replace rename (`rename_noreplace`). If a file appeared in the meantime, the result is `Exists(disk)`, never an overwrite.
  - A replace needs `Replace::IfUnchanged(disk)`, recorded when the user confirmed. The door re-reads and compares the blake3 hash in the same synchronous call as the write; a mismatch is `Changed`.
- **The source Org file is never written by export.** The snapshot is a `String` copy. The IR builder takes `&Document`, never a path, and reads no file.
- **Nothing executes, nothing is fetched.**
  - No Babel: src blocks are code; `:exports results`/`both` change nothing; an existing `#+RESULTS:` element exports as the ordinary element it is.
  - `elisp:`, `shell:` and unknown link types are text.
  - `#+INCLUDE`, `#+SETUPFILE`, `#+BIND` and `#+MACRO` are dropped keyword lines, and `{{{macro}}}` stays literal text. `#+HTML:` is the one keyword line that is not dropped (it is a raw HTML element).
  - `org-export` contains no `std::process`, no `Command::new`, no network and no `std::fs`. The gate's `export-door` stage greps `crates/org-export/src` for `std::process|Command::new|std::fs|\bfs::|std::\{[^}]*\bfs\b|std::net|File::open|read_to_string|typst_kit` and `crates/org-export/Cargo.toml` for `typst-kit|ureq|reqwest`.
  - The Typst world (amended) serves only what it is handed: the generated `main.typ`, `en.typ`, the template's own files, and `assets/<n>.<ext>` for the images in `Assets`. It denies every other file id and every package (`@preview/...` imports fail to compile; the error is shown), and returns no date.
  - Only two new readers of user files exist, both read-only, off the UI thread and in en-app: `export_assets.rs` (linked images, under the extension and size caps) and `user_templates.rs` (`<app data>/templates/`, never following a symlink out of a template's folder).
- **Escaping is total.**
  - Every character of Org text reaches Typst through ezwrite's `esc`/`string_lit` and HTML/XML through `escape_html` (XML-illegal characters become U+FFFD).
  - Markdown escapes `\ ` * _ [ ] < > # + - . ! | ~` where CommonMark would read them.
  - Raw export blocks are the only unescaped text, and only in their own backend.
  - This covers every user string, not only prose: the title and author (`esc` in content, `string_lit` in arguments); the src-block language (Typst: only as `lang: string_lit(..)`; HTML: only through `escape_html` with `"` escaped, in `class="language-…"`); `#+LANGUAGE` (used only if it matches `^[A-Za-z]{2,8}(-[A-Za-z0-9]{1,8})*$`, else `en`; it feeds Typst `set text(lang:)`, HTML `lang=`, XHTML `xml:lang` and the OPF `dc:language`); anchors (`CUSTOM_ID`, `ID`, `h-<n>`: HTML `id`/`href` escaped, Typst `label(string_lit(..))`, never `<…>` markup).
  - Typst `esc` also escapes the `.` of a digit run at the start of a line (`12\. `), so a verse or soft-broken line `1. x` is never a Typst enum.
- **Never lose text.** An Org construct the IR does not model becomes its own text in a paragraph, never nothing. This is ezwrite's rule, kept. The exceptions are the drop rules (Builder's calls), each checked by a golden.
- **Org's drop rules, golden-checked:**
  - drawers (property, LOGBOOK, custom), planning lines, clock lines, `#+` keyword lines and comment lines/blocks;
  - COMMENT subtrees, and subtrees tagged with an exclude tag (default `noexport`), including their children;
  - when any heading has a select tag (default `export`), only those subtrees (the text before the first heading is dropped, as Org does; an untagged ancestor keeps its heading only);
  - an `ARCHIVE`-tagged subtree exports its heading only.
- **Goldens.**
  - `tools/org-golden-export.el` runs `emacs --batch -Q` with `org-export-use-babel nil`, `org-confirm-babel-evaluate t`, `org-export-allow-bind-keywords nil`, `org-export-with-broken-links 'mark`, `HOME`/`XDG_CACHE_HOME` in a temp dir and a 60 s `timeout`.
  - Fixtures contain no `#+INCLUDE`, `#+SETUPFILE` or `#+MACRO ... (eval`.
  - A difference we choose stays in `KNOWN_DIFFS` in `crates/org-export/tests/golden.rs`, with a comment; any other difference fails.
- **No GPUI** in `org-core`, `org-index`, `org-view`, `org-store`, `org-export`, `en-ext` or `en-search`. `org-core` is unchanged.
- **Off the UI thread.** The IR build, every render (Markdown, HTML, DOCX, EPUB, PDF), every Typst compile and page raster, and the door call run on `background_spawn`.
  - Results carry a generation and are dropped unless it is current.
  - Typing on `journal(3_500_000, 7)` with a preview open keeps plan 4's budget (median under 16 ms); the preview's only UI-thread work per edit is restarting a debounce timer.
- **Bounded preview.**
  - The reader compiles at most `PREVIEW_MAX_BYTES` (1,000,000, amended) source bytes, the whole scope for any novel-length file; past it the cap bar shows.
  - It rasterises only the pages in view plus one either side.
  - It holds at most `CACHE_PAGES` (24) page images in total (gallery thumbnails are held apart, one per template, and replaced on landing), and evicted images are released with `cx.drop_image`.
  - Closing the tab drops every task and image.
- **Fonts and families.** Export font families are named only in `crates/org-export/src/template.rs` and the built-in `.typ` files under `crates/org-export/typst/`; the app's UI fonts stay in `en-app/src/fonts.rs`. Font bytes are `include_bytes!` from `crates/org-export/fonts/`. The licence texts ship where `run-windows.sh` already copies from: one `crates/en-app/licenses/OFL-<Family>.txt` per bundled family, `typst-Apache-2.0.txt`, and an MIT notice for any adapted Typst Universe template (OFL condition 2: the licence travels with the font). No font is read from the system. The templates choose their families (OFL or similar); each task reports the exe size.
- **Keys and commands** live only in `crates/en-ext/src/lib.rs`, in all three presets.
  - `no_conflicts`, `no_shadowing` and `no_prefix_clash` pass in every preset.
  - No Windows row begins with `ctrl-x` or `ctrl-c`, and `alt-enter` stays zen.
  - Commands run through `Workspace::run_command`.
- **Motion** uses plan 8's tokens and `fx` only.
  - New page images fade in with `fx::drop_in` (0 px drop, opacity only); the gallery overlay opens and closes with the existing overlay tokens.
  - Nothing animates with `motion = off`, and no effect delays a compile result or an export.
  - Timer constants follow wherever plan 8's stray-constant grep allows them (Task 10a reads `tools/gate.sh`).
- **Tests.**
  - Integration tests are modules of each crate's one binary: `crates/<crate>/tests/it/<name>.rs` plus a `mod <name>;` line in `tests/it/main.rs`, run with `cargo nextest run -p <crate> --profile task`.
  - Headless GUI tests use `#[gpui_kit::test]` and assert on state, text, bytes, page counts, page text (`page_texts`), generations and echo text. Never pixels or font metrics.
  - Linux runs set `WAYLAND_DISPLAY=`.
  - Every test write is into a `TempDir`, each writing, `create_dir_all` and `set_permissions` line ends `// gate: allowed`, and nothing touches `~/org` or the Windows Documents\org folder.
- **No overtesting (user, 2026-11-22).**
  - Each task lists only the few tests (about 3-6) that cover its acceptance bullets and the safety boundary.
  - No exhaustive matrices, no property tests, no test per edge case.
  - Goldens only where Org semantics are in question (Task 4).
- **Every task:** test first (see it fail), implement, `tools/gate.sh` (Expected: `gate: passed`), commit. Tasks 11 and 15 run `tools/gate.sh --full`.

## Review Focus

For the Opus branch review (Task 11), most likely to hurt first (amended).

1. **A replace the user never confirmed, or an Org file overwritten.**
   - A file that appears between the dialog and the write stays.
   - A symlink to an `.org` file is refused.
   - A confirmed replace whose target changed since the bar is refused.
   - New from Template never replaces: `Expect::Absent` publishes with a no-replace rename.

   → Task 1 `new_file_never_replaces`, `refuses_org_targets_and_the_source`, `replace_requires_unchanged_hash`; Task 10g `absent_save_never_replaces`; Task 10h `new_from_template_creates_once`.
2. **Private text leaks into the output.** Each case below must be absent from every format's bytes, not only from the IR:
   - a `:noexport:` subtree's children;
   - a property drawer or LOGBOOK note;
   - a COMMENT subtree;
   - a `# comment` line;
   - a footnote definition referenced only from excluded text;
   - an untagged ancestor's body under select tags;
   - heading properties, which reach templates as data but never the flow.

   → Task 4a/4b fixture `noexport_and_comment` (with `SECRETFOOTNOTE`); Task 6 `private_text_absent_from_every_format`; Task 4c `headings_keep_tags_props_and_src`; Task 7d `resume_sample_entries_show_org_and_dates`.
3. **Something executes, is fetched, or is read that should not be:**
   - a src block with `:exports results`;
   - an `elisp:` link;
   - `#+INCLUDE: "/etc/passwd"`;
   - a Typst-looking string in the prose;
   - a user template calling `read("/etc/passwd")` or importing `@preview`;
   - a template folder symlinked outside;
   - an image link to a non-image file, or to a huge one.

   → Task 2 `include_and_setupfile_are_dropped_lines`; Task 7a `typst_syntax_in_prose_is_literal`, `world_serves_only_its_files`; Task 9 `assets_load_only_images_under_the_caps`; Task 10f `bad_user_templates_never_default`.
4. **A big file or fast typing stalls the app.** With a 1 MB scope and the whole book live:
   - typing with the reader open stays within plan 4's budget;
   - stale compiles never land;
   - a 100k-word re-typeset is measured, not assumed.

   → Task 10a `stale_generation_dropped`, `scope_capped_at_heading_boundary`; Task 10c `typing_with_preview_open_keeps_budget` (ignored, `--full`); Task 7b `novel_retypeset_time`.
5. **The reader disagrees with the file it exports.**
   - The PDF written equals `Document::to_pdf` of the document the reader showed, for the same template and generation. This holds only when the reader is current and uncapped: Export runs Task 9's flow, which rebuilds from a fresh, uncapped snapshot.
   - A narrowed tab reads and exports the subtree, not the file.
   - Picking a template never edits the file.

   → Task 7a `preview_document_is_the_pdf`; Task 10b `narrowed_tab_previews_and_exports_subtree`; Task 10e `gallery_lists_kind_and_pick_remembers`.

---

## Shared interfaces

### `org_store::export` (Task 1, done)

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replace { Never, IfUnchanged(Disk) }
pub struct ExportWrite<'a> { pub path: &'a Path, pub bytes: &'a [u8], pub source: &'a Path, pub replace: Replace }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportWriteError {
    OrgTarget, SameAsSource, NotAFile /* not a regular file, or a dangling symlink */, SpecialName, NoFolder,
    Protected(String),
    Exists(Disk),   // the target exists (found before writing, or by the no-replace rename); ask the user
    Changed,        // IfUnchanged, but the file's hash differs now
    Io(String),
}
/// The refusals, without writing; `Ok(Some(disk))` = the target exists (raise the replace bar with it).
pub fn check_export_target(path: &Path, source: &Path) -> Result<Option<Disk>, ExportWriteError>;
/// check_export_target, then write: Never → atomic::write_new; IfUnchanged(d) → verify(path, &Expect::File(d)) == Same → atomic::write_atomic.
pub fn write_export(req: &ExportWrite) -> Result<Disk, ExportWriteError>;
// atomic.rs (crate-private):
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()>; // temp beside, fsync, rename_noreplace(tmp, path); temp removed on failure; AlreadyExists passes through
// Task 10g: `save` with Expect::Absent publishes through write_new; AlreadyExists → re-verify: Changed(l) → SaveError::Conflict(Changed(l)); Same (dangling symlink) → SaveError::Io("<name> is a link to a missing file; nothing was written").
```

### `org_export::ir` (Task 2; widened in Tasks 3 and 4c)

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTo { Web(String), File(String), Anchor(String), None }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Doc, Para, Heading(usize), Quote, Center, Verse, Bullet, Ordered, Descriptive, Item, Term,
    CodeBlock /* text = code */, Example /* text */, Rule /* also scene breaks */, Raw(String /* backend */),
    Table, Row { header: bool }, Cell,
    Em, Strong, Underline, Strike, InlineCode /* code and verbatim; text */,
    Link(LinkTo), Image(String /* src */), Text, SoftBreak, HardBreak,
    Footnote /* 4c: at the reference; children = the definition's blocks */,
    Figure /* 4c: [Table | Para(Image)], then Caption */, Caption /* inline children */,
    TocHere(usize /* depth */),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub kind: Kind, pub text: String, pub children: Vec<Node>,
    pub anchor: Option<String> /* headings */, pub lang: Option<String> /* code */,
    pub src: std::ops::Range<usize> /* 4c: blocks and headings; inline 0..0 */,
    pub tags: Vec<String> /* 4c: headings, lower-cased */,
    pub props: Vec<(String, String)> /* 4c: heading properties (keys upper-cased); image ("width", ..) */,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Toc { #[default] Default, Off, Depth(usize) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    pub title: String /* "" when no #+TITLE (Org) */, pub stem: String /* 4c */,
    pub author: Option<String>, pub language: Option<String>,
    pub meta: Vec<(String, String)> /* 4c: keyword lines, key upper-cased, in order, repeats kept */,
    pub template: Option<String> /* 4c: #+EXPORT_TEMPLATE */, pub toc: Toc /* 4c */, pub words: usize /* 4c */,
    pub root: Node,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope { File, Subtree(usize /* headline index */) }
pub fn org_to_ir(doc: &org_core::Document, scope: Scope, file_stem: &str) -> Export; // from_org.rs; total, never panics
pub fn dump(e: &Export) -> String; // the golden format (Task 4a; footnotes in 4b)
pub fn plain(n: &Node) -> String;  // ezwrite's
```

### Formats and templates (Tasks 5-7d)

Derive exception: `Template`, `Tokens`, `PageSize` and `Mark` hold `f32` and cannot be `Eq`, and `pdf::Document` is not `Clone`; Task 11's CLAUDE.md bullet records it.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum Format { Markdown, Html, Pdf, Docx, Epub }
pub const FORMATS: &[FormatSpec]; // id, label, blurb, extension: "md","html","pdf","docx","epub" (ezwrite's EXPORT_FORMATS, adapted)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocKind { Novel, Manuscript, Story, Article, Report, Document, Resume, Letter, Ebook } // id(): "novel", ..
#[derive(Debug, Clone, Copy, PartialEq)] pub struct PageSize { pub w_pt: f32, pub h_pt: f32 }
#[derive(Debug, Clone, PartialEq)] pub struct Tokens { /* ezwrite's designs::Spec + numbered, accent, page_numbers, max_width_em, page: PageSize */ }
#[derive(Debug, Clone, PartialEq)]
pub enum TypstSrc { Builtin(&'static str), User { main: String, files: Vec<(String /* relative, '/' */, Vec<u8>)> } }
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub id: String, pub label: String, pub kind: DocKind, pub formats: Vec<Format>, pub default_format: Format,
    pub tokens: Tokens, pub typst: TypstSrc, pub sample: Option<String /* Org text */>, pub user: bool,
}
pub const API_VERSION: u32 = 1;
pub fn builtins() -> Vec<Template>;            // batch 1: document, article, novel, manuscript, resume-classic
                                                // batch 2: story, report, resume-modern, cover-letter, letter, ebook, manuscript-mono
pub fn builtin(id: &str) -> Option<Template>;
pub fn sample_assets(template_id: &str) -> Assets; // Task 7a: the made-up images a built-in sample links (samples/images/, include_bytes!)
// template::materialise(e: &Export, kind: DocKind) -> Export  (crate-private, Task 5): resume/manuscript props and meta as paragraphs; build applies it to every format but PDF
pub fn user_template(id: &str, toml: &str, main: String, files: Vec<(String, Vec<u8>)>, sample: Option<String>) -> Result<Template, String>;
pub fn guess_kind(e: &Export) -> DocKind;
#[derive(Debug, Clone, PartialEq, Eq, Default)] pub struct Assets { pub images: std::collections::BTreeMap<String /* src as written */, Vec<u8>> }
pub fn build(e: &Export, format: Format, t: &Template, a: &Assets) -> Result<Vec<u8>, ExportError>; // lib.rs; Markdown ignores a and reads t.kind only for materialise
#[derive(Debug, Clone, PartialEq, Eq)] pub enum ExportError { Pdf(String) }
pub fn suggested_name(title: &str, format: Format) -> String; // ezwrite's, "export" fallback; callers pass title, else stem
pub mod pdf {
  pub struct Document; pub fn document(e: &Export, t: &Template, a: &Assets) -> Result<Document, String>;
  impl Document { pub fn page_count(&self) -> usize; pub fn page_size_pt(&self, i: usize) -> Option<(f32, f32)>;
                  pub fn render_page(&self, i: usize, px_per_pt: f32) -> Result<Rendered, String>; pub fn to_pdf(&self) -> Result<Vec<u8>, String>;
                  pub fn marks(&self) -> Vec<Mark>; }
  #[derive(Debug, Clone, PartialEq)] pub struct Mark { pub src: usize, pub page: usize, pub y_pt: f32, pub heading: Option<(usize /* level */, String /* title */, String /* anchor */)> }
  pub fn page_texts(e: &Export, t: &Template, a: &Assets) -> Result<Vec<String>, String>;
  pub struct Rendered { pub width: u32, pub height: u32, pub rgba: Vec<u8> }
}
```

### en-app (Tasks 8-10h)

```rust
// export_job.rs (pure)
pub struct ExportSnapshot { pub source: PathBuf, pub text: String, pub scope: Scope, pub version: u64, pub stem: String }
pub fn snapshot_of(path: Option<&Path>, text: &str, lossy: bool, narrowed: Option<usize>, version: u64) -> Result<ExportSnapshot, String>; // Err = echo text
pub fn start_dir(source: &Path, remembered: Option<&Path>) -> PathBuf;
pub fn choose_template<'a>(e: &Export, remembered: Option<&str>, all: &'a [Template]) -> &'a Template; // all = built-ins first, then loaded user templates; never defaults to a user template
// app data via AppData::write: export-dirs.json { "<source>": "<folder>" }, export-templates.json { "<source>": "<template id>" },
// reader-places.json { "<source>\t<template id>": { "anchor": "..", "zoom": ".." } }
// export_assets.rs
pub fn collect_assets(e: &Export, source: &Path) -> (Assets, Vec<String>);
pub const IMAGE_MAX_BYTES: u64 = 20 << 20; pub const ASSETS_MAX_BYTES: u64 = 200 << 20;
// user_templates.rs
pub fn load_all(data_dir: &Path) -> Vec<Result<Template, (String, String)>>; pub const USER_TEMPLATE_MAX_BYTES: u64 = 50 << 20;
// export_preview_model.rs (pure)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)] pub struct Gen(pub u64);
pub struct PreviewModel<T> { pub gen: Gen, pub template: String, pub cache: PageCache<T>, pub sizes: Result<Vec<(f32, f32)>, String>, pub thumbs: BTreeMap<String, T> }
impl<T> PreviewModel<T> { pub fn bump(&mut self) -> Gen; pub fn land_doc(&mut self, g: Gen, sizes: Result<Vec<(f32, f32)>, String>) -> bool;
                          pub fn land_page(&mut self, g: Gen, page: usize, img: T) -> Option<Vec<T>> /* evicted */;
                          pub fn land_thumb(&mut self, g: Gen, id: &str, img: T) -> Option<T> /* replaced */; pub fn close(&mut self) -> Vec<T>; }
#[derive(Debug, Clone, Copy, PartialEq)] pub enum Zoom { FitWidth, FitPage, Scale(f32) }
pub const ZOOM_STEPS: [f32; 8] = [0.5, 0.67, 0.8, 1.0, 1.25, 1.5, 2.0, 3.0];
pub fn cap_scope(doc: &Document, scope: Scope, max: usize) -> (Range<usize>, Option<(usize, usize)> /* shown, total sections */);
pub fn visible_pages(scroll_top: f32, pane_h: f32, page_h_px: &[f32], gap: f32) -> Range<usize>;
pub fn place_of(marks: &[Mark], anchor: &str) -> Option<(usize, f32)>;
pub fn anchor_at(marks: &[Mark], page: usize, y_pt: f32) -> Option<String>;
pub fn source_at(marks: &[Mark], page: usize, y_pt: f32) -> Option<usize>;
pub const PREVIEW_MAX_BYTES: usize = 1_000_000; pub const CACHE_PAGES: usize = 24;
pub const PREVIEW_DEBOUNCE_MS: u64 = 2_000; pub const THUMB_PX_PER_PT: f32 = 0.3;
```

Commands (Task 8), all `in_mx`, enabled `HasTab` unless noted:

| id | M-x name | menu | Emacs | Windows | macOS |
|---|---|---|---|---|---|
| `app::export_preview` | `org-export-preview` | File 36 "Reader / Export Preview…" | `ctrl-c ctrl-e` | `ctrl-shift-e` | `cmd-shift-e` |
| `app::export_markdown` / `_html` / `_pdf` / `_docx` / `_epub` | `org-export-to-markdown` … `-epub` | File 37 "Export As ▸" (submenu labels "Markdown…" etc.; flat entries if the menu bar has no submenus) | none | none | none |
| `app::export_pin_template` | `export-pin-template` | none | none | none | none |
| `app::new_from_template` (always enabled) | `new-from-template` | File "New from Template…" | none | none | none |
| `app::sample_documents` (always enabled) | `sample-documents` | Help "Sample Documents" | none | none | none |
| `preview::template_pick` | `export-preview-template` | none | `t` in `ExportPreview` | same | same |
| `preview::export` | `export-preview-export` | none | `enter` in `ExportPreview` | `enter` | `enter` |
| `preview::format_next` | `export-preview-next-format` | none | `f` | `f` | `f` |
| `preview::contents` | `export-preview-contents` | none | `c` | `c` | `c` |
| `preview::jump_to_source` | `export-preview-jump-to-source` | none | `o` | `o` | `o` |
| `preview::zoom_in` / `zoom_out` | `export-preview-zoom-in` / `-out` | none | `+` (and `=`) / `-` | same | same |
| `preview::zoom_width` / `zoom_page` | `export-preview-fit-width` / `-fit-page` | none | `w` / `p` | same | same |
| `preview::page_down` / `page_up` | `export-preview-next-page` / `-previous-page` | none | `space`, `pagedown` / `shift-space`, `pageup` | same | same |
| `preview::first_page` / `last_page` | `export-preview-first-page` / `-last-page` | none | `home` / `end` | same | same |
| `preview::close` | `export-preview-quit` | none | `q` in `ExportPreview` | `escape` | `escape` |

Full window reuses the existing zen command (`alt-enter`, #112); there is no new key for it. The key context is new: `pub const EXPORT_PREVIEW: &str = "ExportPreview";`.

## File map

- Create:
  - `crates/org-store/src/export.rs`, `crates/org-store/tests/it/export.rs` (done);
  - `crates/org-export/{Cargo.toml, src/{lib,ir,from_org,inline,dump,template,markdown,html,docx,epub,zip}.rs, src/pdf/{mod,markup,preview}.rs, typst/*.typ, samples/*.org, samples/images/*, fonts/*.ttf, tests/it/{main,ir,golden,formats,pdf}.rs, tests/golden/*.org|*.dump}`;
  - `crates/en-app/licenses/` (one OFL text per bundled family, `typst-Apache-2.0.txt`, any adapted template's MIT notice);
  - `tools/org-golden-export.{el,sh}` (done);
  - `crates/en-app/src/{export_job,export_run,export_assets,export_preview_model,export_preview,user_templates,new_from_template}.rs`, `crates/en-app/tests/it/{export_run,export_preview,new_from_template}.rs`;
  - `docs/user/{export,templates}.md`.
- Modify:
  - `crates/org-store/src/{lib,atomic}.rs`;
  - `crates/org-fixtures/src/lib.rs` (`novel`);
  - `crates/en-app/{Cargo.toml, src/{lib,dock,workspace,commands,menu_bar}.rs}`;
  - `crates/en-ext/src/lib.rs`;
  - `tools/gate.sh` (the `export-door` stage);
  - `CLAUDE.md` (a "Plan 11 (export) rules" section and the writer list);
  - `docs/perf.md`.

---

## Part A — the door and the core (no GPUI)

### Task 1: org-store — the export door, and the gate learns it

**Files:**
- Create: `crates/org-store/src/export.rs`, `crates/org-store/tests/export.rs`
- Modify: `crates/org-store/src/{lib.rs,atomic.rs}`, `tools/gate.sh`, `CLAUDE.md`

**Interfaces:**
- Consumes: `atomic::write_atomic`, `rename::rename_noreplace`, `verify`, `hash`, `Disk`, `Expect`, `org_index::protect::check_not_protected`.
- Produces: `Replace`, `ExportWrite`, `ExportWriteError`, `check_export_target`, `write_export` (Shared interfaces); `atomic::write_new`.

- [ ] **Step 1: Write the failing tests** in `tests/export.rs`. Everything is in a `TempDir`; writing lines end `// gate: allowed`.
  - `writes_new_file`: `out.html` absent, `Replace::Never` → `Ok(disk)`, bytes on disk equal, `disk.hash == hash(bytes)`, no `.emacsnext-tmp` left in the folder.
  - `new_file_never_replaces`: create `out.pdf` with `b"old"` first, then `Replace::Never` → `Err(Exists(_))`, and the file still holds `b"old"`. Also `write_new` straight onto an existing file (unit test in `atomic.rs`, no early check) → `AlreadyExists`, and the old bytes stay.
  - `replace_requires_unchanged_hash`: `check_export_target` → `Ok(Some(d))`. Then:
    - change the file;
    - `write_export` with `IfUnchanged(d)` → `Err(Changed)`, file unchanged;
    - a fresh `check_export_target` → `IfUnchanged(d2)` → `Ok`, new bytes.
  - `refuses_org_targets_and_the_source`:
    - `x.org`, `X.ORG`, `y.org_archive`, `notes.org.` and `notes.org ` → `OrgTarget`;
    - (Unix) `out.html` symlinked to `notes.org` → `OrgTarget`, and `notes.org` is unchanged;
    - with source `notes.txt`, the target `notes.txt` and (Unix) a symlink `out.html` → `notes.txt` both give `SameAsSource`, and `notes.txt` is unchanged.
  - `refuses_missing_folder_special_names_and_guard`:
    - `nope/out.md` → `NoFolder`, with no folder created;
    - `.#out.md`, `out.md~` and `out.html:x.org` → `SpecialName`;
    - a directory, a dangling symlink and (Unix) a FIFO → `NotAFile`, nothing read, nothing written;
    - with the guard on, `~/org/.emacsnext-guard-test/out.md` → `Protected(_)`, nothing created.
- [ ] **Step 2:** Run `cargo test -p org-store --test export`. Expected: FAIL (no `write_export`).
- [ ] **Step 3: Implement** `export.rs` and `atomic::write_new` as in Shared interfaces.
  - The check order is:
    1. special name (including `:`);
    2. `.org` on the spelled name, trailing `.` and ` ` stripped;
    3. the guard on the spelled path;
    4. the parent exists;
    5. existence by `symlink_metadata`. If the target exists, its `metadata` must be `is_file()` and it must canonicalise, else `NotAFile` (checked before any read). Then canonicalise (the parent always, the target if it exists): `.org` on the canonical name, the guard again on the canonical path (a tempdir symlink into `~/org` is refused), not the same file as the source (file identity, not canonical strings);
    6. exists → `Some(disk)` from `org_store::load`'s hash.
  - `write_new` creates its temp exactly as `write_atomic` does (same naming) and publishes with `crate::rename::rename_noreplace`.
- [ ] **Step 4: Gate.** Add the `export-door` stage to `tools/gate.sh` after `fs-write-grep`. It fails when:
  - `grep -rn "write_export(" crates --include=*.rs` lists a file other than `crates/org-store/src/export.rs`, `crates/org-store/tests/export.rs` or `crates/en-app/src/export_run.rs`;
  - `write_new(` appears outside `crates/org-store/src/{atomic,export}.rs`;
  - `crates/org-export/src` (once it exists) matches `std::process|Command::new|std::fs|\bfs::|std::\{[^}]*\bfs\b|std::net|File::open|read_to_string|typst_kit`, or `crates/org-export/Cargo.toml` matches `typst-kit|ureq|reqwest` (so `use std::{fs, io}` does not pass).

  The fs-write allow list is not changed.
- [ ] **Step 5: CLAUDE.md.** Add a "Plan 11 (export) rules" section with:
  - the first Global Constraints bullet and the door's refusals, in two lines;
  - two amendments to plan 2's rules, so they no longer say "only": orgize is also used in `org-export/src/inline.rs` under the same rules (one `ParseConfig` per document, `catch_unwind`, `UseSubSuperscript::Nil`, BOM stripped); export typeset font families are named only in `org-export/src/theme.rs` (UI families stay in `en-app/src/fonts.rs`).

  Add `org_store::write_export` (bytes through `atomic.rs`) to the Rules writer sentence. Also amend the plan 5 line "renames only in `org_store::move_file`": `atomic.rs` also publishes `write_new`'s own temp file through `rename_noreplace`, as `write_atomic` publishes its temp through `fs::rename`; that is not a user-file rename.

  Spec: update the export rows of `docs/superpowers/specs/2026-11-17-emacsnext-design.md` to say Org → in-memory tree → each format, Markdown being one output (done with this plan's ruling; check it still reads so).
- [ ] **Step 6:** Run `cargo test -p org-store` then `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 7:** Commit `feat(store): write_export — the export door; never replaces unconfirmed, never an .org file`.

### Task 2: org-export — the crate, the IR, blocks, drop rules and scope

**Files:**
- Create: `crates/org-export/{Cargo.toml, src/{lib,ir,from_org}.rs, tests/ir.rs}`. `Cargo.toml` has `publish = false`, `org-core`, `org-view`, `orgize =0.10.0-alpha.10` (inline use starts in Task 3), the four `typst*` crates at `=0.15.1` and `crc32fast` (Step 0).

**Interfaces:**
- Consumes: `org_core::{Document, Outline, Headline, subtree_range, list_of, table_at, FileSettings}`, `org_view::lines::{classify, LineKind, BlockKind}`.
- Produces: `ir::{Kind, Node, LinkTo, Export, Scope, org_to_ir, plain}` (Shared interfaces). In this task, inline content is one `Text` node per line joined by `SoftBreak`; Task 3 replaces that.

- [ ] **Step 0: Typst build check, before anything is built on it.** Create `crates/org-export/Cargo.toml` with all its dependencies and a `lib.rs` that names one Typst item (so it links). Resolution was checked when this plan was written (2026-11-22): a scratch crate with `gpui-kit =0.9.0`, the four `typst*` `=0.15.1`, `orgize` and `image 0.25` locks offline at 932 packages, with duplicates only and no clash. Run `cargo build -p org-export`, `tools/run-windows.sh --build` and `cargo test --workspace --no-run`. Expected: all build. Record in the report: the release `en-app` size (Linux and Windows) before and after, the growth of `CARGO_TARGET_DIR`, and the wall time of `--no-run` before and after (en-app has about 78 integration test binaries; each that links a `Workspace` will link Typst; the shared target is already about 124 GB, so delete finished targets). If a build fails for a reason the brief cannot fix in a few turns, stop and report: PDF and the previewer then need an architect ruling (newer typst with ezwrite's API adapted, or PDF out of v1). Expected growth is roughly +20-30 MB for the exe.
- [ ] **Step 1: Write the failing tests** (`tests/ir.rs`, inline Org strings). Org's keep-and-drop semantics (drawers, planning, comments, COMMENT, `noexport`, select tags, ARCHIVE, every block kind) are checked by Task 4's goldens, not here. These cover what goldens cannot:
  - `blocks_smoke`: a paragraph, a nested `-` list and a src block with a language give `Para`, `Bullet > Item > Bullet`, and `CodeBlock` with `lang == Some("rust")`; a `:noexport:` subtree's child paragraph is absent.
  - `subtree_scope_promotes` (also: a `#+LANGUAGE` that fails `^[A-Za-z]{2,8}(-[A-Za-z0-9]{1,8})*$` gives `en`): `Scope::Subtree(i)` of a level-2 heading with a level-4 child. The title is the heading's plain title (or `EXPORT_TITLE`), the child is `Heading(2)`, and nothing outside `subtree_range` appears.
  - `include_and_setupfile_are_dropped_lines`: `#+INCLUDE: "/etc/passwd"`, `#+SETUPFILE: https://x/y.org`, `#+BIND: a 1` and `#+MACRO: m (eval (shell-command "x"))` give no node, and `{{{m}}}` stays literal text.
  - `unclosed_block_and_crlf_bom_are_text`: an unclosed `#+BEGIN_SRC` is paragraphs (plan 2's rule); a CRLF file with a BOM gives the same IR as its LF, no-BOM twin.
- [ ] **Step 2:** Run `cargo test -p org-export --test ir`. Expected: FAIL.
- [ ] **Step 3: Implement** `org_to_ir`. Walk `classify(doc)` lines in the scope's range.
  - Headings come from `doc.outline`: relative level = level − root level + 1 for a subtree, absolute otherwise. A heading's anchor is its `CUSTOM_ID`, else `ID`, else `h-<index>`.
  - Excluded subtrees are skipped by `subtree_end`.
  - Lists come from `list_of`, tables from `table_at` (one `Text` per cell for now), and a block's body is its text verbatim (src and example: common indentation removed, as Org does).
  - Title is `#+TITLE`, else `file_stem`; `#+AUTHOR` and `#+LANGUAGE` are read too (`#+LANGUAGE` only if it passes the Global Constraints' pattern, else `en`).
  - Anything unrecognised becomes a paragraph of its own text.
- [ ] **Step 4:** Run the tests, then `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): org-export crate — IR, blocks, Org's drop rules, subtree scope`.

### Task 3: org-export — inline objects, links and tables

**Files:**
- Create: `crates/org-export/src/inline.rs`
- Modify: `crates/org-export/src/{from_org,ir}.rs`, `crates/org-export/tests/ir.rs`

**Interfaces:**
- Consumes: Task 2's builder; `org_view`'s orgize rules (one `ParseConfig` per document, TODO words flattened, `UseSubSuperscript::Nil`, `cfg.clone().parse(chunk)` inside `catch_unwind`, BOM stripped); `org_core::parse_link`.
- Produces: `inline::inlines(cfg: &ParseConfig, text: &str, resolve: &dyn Fn(&org_core::LinkTarget) -> LinkTo) -> Vec<Node>`, where `resolve` maps internal, custom-id and `id:` targets to an anchor when the heading is in the export, used for paragraph, item, term, cell and heading-title chunks. If parsing panics, the result is one `Text` node of the chunk (never lost); the one `catch_unwind` is `pub(crate) fn guarded(chunk: &str, f: impl FnOnce() -> Vec<Node>) -> Vec<Node>`. Consider making `org_view::inline::config_for` public and reusing it, so the two crates cannot drift on TODO flattening. Tables: `Row { header }`, where the rows above the first rule line are headers when a rule exists; rule lines, `#+TBLFM` and cookie-only rows (`<l>`, `<10>`) are dropped.

- [ ] **Step 1: Write the failing tests.** Inline semantics (emphasis, code, link kinds, table headers) are checked by Task 4's `inline`, `links` and `tables` goldens. These cover the safety rules and the fallback:
  - `executable_links_are_text`: `[[elisp:(delete-file "x")][run]]` and `[[shell:rm -rf ~][go]]` give `Text("run")`/`Text("go")`, and the tree has no `Link` node.
  - `orgize_panic_keeps_the_chunk`: `inline::guarded(chunk, f)` (the one `catch_unwind` site, which `inlines` calls) given a closure that panics returns exactly one `Text` node equal to the chunk.
  - `table_with_rule_has_header_and_drops_cookie_row`: `| a | b |\n|---|\n| <l> | |\n| *x* | y |\n#+TBLFM: $2=1` gives one header row (`a`, `b`) and one body row whose first cell holds `Strong`.
- [ ] **Step 2:** Run `cargo test -p org-export --test ir`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement. Map orgize's bold, italic, underline, strike, code, verbatim, link, line-break and plain-text nodes; footnote references, macros, targets and anything else become their own raw text. Classify a link's path with `parse_link`.
- [ ] **Step 4:** Run the tests and `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): inline objects, links that never execute, tables`.

### Task 4a: Emacs goldens for export — driver, dump format, fixtures

**Files:**
- Create: `tools/org-golden-export.{el,sh}`, `crates/org-export/src/dump.rs`, `crates/org-export/tests/golden/*.org` (+ `.cmd` for subtree cases), the generated `*.dump`

**Interfaces:**
- Produces: `ir::dump(&Export) -> String`, one line per block, two spaces of indent per nesting level:
  - `TITLE <t>`, `H<n> <inl>`, `P <inl>`, `UL`/`OL`/`DL`, `LI <inl>`, `DT <inl>`, `QUOTE`, `VERSE`, `CENTER`, `CODE <lang|-> <text>`, `EXAMPLE <text>`, `TABLE`, `TR head|body`, `TD <inl>`, `HR`, `RAW <backend> <text>`;
  - inline: text as is (runs of whitespace → one space, trimmed at block edges), `[b:..]`, `[i:..]`, `[u:..]`, `[s:..]`, `[c:..]`, `[a <href>|..]` (href `web:`, `file:` or `#anchor`), `[img <src>]`, `[br]`;
  - `\n` inside CODE and EXAMPLE text is written `⏎`.
- The elisp side: `org-export-define-backend 'en-golden` with transcoders for exactly these elements and objects, emitting the same lines. It runs through `org-export-as 'en-golden subtreep nil nil ext-plist`, where `ext-plist` holds the Builder's calls' fixed options and the Global Constraints' safety bindings.
  - For a subtree case, `<case>.cmd` holds `line=<n>`: point goes to that heading and `subtreep` is `t`, writing `<case>.subtree.dump`.
  - Checkbox items dump `[ ] `/`[X] `/`[-] ` before their text.
  - An unresolved link dumps its description: the link transcoder wraps its resolve call in `condition-case` and catches `org-link-broken`, so `org-export-with-broken-links 'mark`'s `[BROKEN LINK: …]` never reaches the dump.

- [ ] **Step 1: Write the fixtures** (synthetic; corpus content is never committed):
  - `blocks` (every block kind);
  - `noexport_and_comment` (`:noexport:` with children, COMMENT, `# line`, drawers, LOGBOOK, planning, CLOCK);
  - `select_tags`, `archive`;
  - `inline` (emphasis, code, verbatim, line break);
  - `links` (web, bare, file .org, internal heading, custom-id, id, elisp, shell, image);
  - `lists` (nested, ordered with counter, descriptive, checkboxes);
  - `tables` (header rule, no rule, cookie row, TBLFM);
  - `src_results` (`:exports results` with a `#+RESULTS:` block; nothing runs);
  - `deep` (a level-9 heading);
  - `subtree` (with `.cmd`);
  - `crlf_bom`;
  - `footnotes`, `macros`, `options` (a `#+OPTIONS: toc:t todo:t` line).
- [ ] **Step 2:** Write `tools/org-golden-export.sh` in the shape of `tools/org-golden-table.sh` (`HOME`/`XDG_CACHE_HOME` temp dir, `LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org -l ox`), then run it. Expected: one `.dump` per fixture (and `.subtree.dump` for `subtree`), no Emacs prompt, no `Evaluate this` message in the output.
- [ ] **Step 3:** Implement `dump.rs`. Add `tests/golden.rs`: for each `*.org`, `Document::parse` → `org_to_ir` → `dump`, compared with the `.dump`. Add `const KNOWN_DIFFS: &[(&str, &str)]` (case, reason), and use `crates/org-core/tests/list_golden.rs` as the model. Run `cargo test -p org-export --test golden`. Expected: FAIL on some cases (they are Task 4b's).
- [ ] **Step 4:** Commit `test(export): Emacs 30.2 goldens for what Org exports` (tests marked `#[ignore = "task 4b"]` where they fail, so the gate passes; run `tools/gate.sh`).

### Task 4b: org-export — match Org's goldens, and the #287 rulings

**Files:**
- Modify: `crates/org-export/src/{from_org,inline,dump}.rs`, `crates/org-export/tests/it/{golden,ir}.rs`, `crates/org-export/tests/golden/{footnotes,noexport_and_comment}.org` (+ regenerated `.dump`s), `tools/org-golden-export.el`

The rulings on the five contradictions #286 found (amendment 1, 2026-11-26; see Builder's calls): text before the first heading is dropped when a select tag is used (Org); an untagged ancestor of a selected subtree keeps its heading only (`KNOWN_DIFFS`, privacy); heading levels are Org's relative levels (level − the smallest exported heading level + 1, in file and subtree scope); with no `#+TITLE` the title is empty (Org; `Export.stem` is Task 4c's); a subtree's title stays plain text (`KNOWN_DIFFS`). Task 3's notes are bugs in ours (Emacs wins): a description-less internal link shows the heading's text without the stars, CUSTOM_ID matching folds case as Org does, statistics cookies (`[1/2]`) are dropped (`stat:nil`), checkbox items dump their box, bare and angle URLs are links, a description-less image link is an `Image`. Task 2's and Task 3's IR tests are updated to these rulings: `subtree_scope_promotes` expects `Heading(1)`, and a test that expected the stem as a missing title expects `""`. "Plain text" for a subtree title means the title's inline nodes with marks removed (`plain`), so `The *root* heading` gives `The root heading`.

- [ ] **Step 1: Footnotes in the dump.** In `tools/org-golden-export.el` the footnote-reference transcoder emits `[fn <n>]` (`org-export-get-footnote-number`) and the document ends with one `FN <n> <inl>` line per definition, in reference order (`org-export-collect-footnote-definitions`). `dump.rs` writes the same. To `noexport_and_comment.org` add a definition holding `SECRETFOOTNOTE` that is referenced only from inside the `:noexport:` subtree, and to `footnotes.org` a definition placed inside a `:noexport:` subtree but referenced from kept text, plus an inline `[fn:: anonymous]`. Regenerate with `tools/org-golden-export.sh`. Footnote definitions leave the flow in 4b, so `noexport_and_comment` (with `SECRETFOOTNOTE`) passes. The `footnotes` case stays `#[ignore = "task 4c"]`; 4c builds `Footnote` and removes that ignore. No temporary footnote form is written.
- [ ] **Step 2:** Remove the `#[ignore]`s except `footnotes`'s. Run `cargo nextest run -p org-export --profile task -E 'test(golden)'`. Expected: FAIL; list each case's first differing line.
- [ ] **Step 3:** Fix the IR builder until every case passes (`footnotes` excepted, see Step 1).

  `KNOWN_DIFFS: &[(&str /* case */, &str /* Org's line */, &str /* our line, "" = absent */, &str /* reason */)]`. Before comparing, the test replaces each listed Org line with ours (or removes it). The rest of the case must then match exactly, and a listed line that does not occur fails. Each entry has a one-line reason. The entries are:
  - `macros`: the expanded line becomes the literal `{{{…}}}` line;
  - `options`: `H1 TODO A task` becomes `H1 A task`;
  - `select_tags`: the line `P PARENT-BODY …` is absent (privacy);
  - `subtree.subtree`: `TITLE The [b:root] heading` becomes `TITLE The root heading`;
  - `deep`, only if Org's levels differ.

  Any other difference is a bug in ours; Emacs wins.
- [ ] **Step 4:** Run `cargo nextest run -p org-export --profile task` and `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 5:** Commit `fix(export): IR matches Org's export tree (goldens); footnotes in the dump`.

### Task 4c: org-export — the IR for writers' documents

**Files:**
- Modify: `crates/org-export/src/{ir,from_org,inline,dump}.rs`, `crates/org-export/tests/it/ir.rs`
- Modify: `crates/org-fixtures/src/lib.rs` (`novel(words, seed)`)

**Interfaces:**
- Consumes: Task 4b's builder.
- Produces: the widened `Kind`, `Node`, `Export`, `Toc` (Shared interfaces), `org_fixtures::novel(words: usize, seed: u64) -> String` (a `#+TITLE`/`#+AUTHOR` header, a `:frontmatter:` dedication, level-1 chapters of about 4,000 words, paragraphs of made-up prose, a `* * *` scene break per chapter, one footnote per chapter; deterministic).
  - **Footnotes:** a reference (`[fn:1]`, `[fn:name]`, inline `[fn:: text]`, `[fn:name: text]`) becomes a `Footnote` node at its place whose children are the definition's blocks; definitions leave the flow. Numbering is the renderers'. A definition is found anywhere in the document (Org); a reference whose definition is missing keeps its literal text. Only references in exported text produce notes.
  - **Figures:** `#+CAPTION:` above a table or an image paragraph wraps it in `Figure` with a trailing `Caption` (inline children). `#+ATTR_ORG: :width 300` (any `#+ATTR_*` `:width`) goes into the image node's `props` as `("width", "300")`.
  - **TOC:** `#+TOC: headlines N` is a `TocHere(N)` node where it stands (any other `#+TOC:` form is a dropped keyword line). `#+OPTIONS:` is read only for `toc:` (`t` → `Depth(usize::MAX)`, `nil` → `Off`, `N` → `Depth(N)`); default `Toc::Default` (the template decides).
  - **Scene breaks:** a paragraph whose whole text is `* * *`, `***` or `⁂` (after trimming), and Org's rule `-----`, are `Rule`. (`#` alone is an Org comment line, so it is not a form. A column-0 `***` may scan as a heading, so samples use the indented `* * *` or `-----`.)
  - **Headings:** `tags` (as written, lower-cased) and `props` (the property drawer's keys upper-cased, values as written; `ID`/`CUSTOM_ID` included) are kept on the `Heading` node. The drawer itself still never reaches the flow.
  - **Anchors are unique:**
    - among exported headings in file order, the first keeps its `CUSTOM_ID`/`ID`;
    - a later duplicate, or a value equal to a generated `h-<n>`, gets `h-<index>`, and links by that value resolve to the first, as Org's do;
    - empty values are ignored.

    (A Typst `link(label(..))` to a duplicate label fails the whole compile.)
  - **Metadata:** `Export.meta` holds every `#+KEY: value` keyword line of the file's preamble and body (key upper-cased, in order, repeats kept, e.g. several `#+TO:`), except `INCLUDE`, `SETUPFILE`, `BIND`, `MACRO`, `OPTIONS`, `TOC`, `CAPTION`, `ATTR_*`, `HTML`. `Export.template` is `#+EXPORT_TEMPLATE`'s value. `Export.words` counts the words of the exported text (whitespace-separated runs in `plain(root)`, footnotes included). `Export.stem` is the `file_stem` argument. **`Export.meta`, `template` and `toc`** are read from the preamble (always) and from kept sections. A keyword line inside an excluded or COMMENT subtree never reaches them.
  - **Source offsets:** every block and heading node's `src` is its byte range in the source text (inline nodes `0..0`).
- [ ] **Step 1: Write the failing tests** (`tests/it/ir.rs`):
  - `footnotes_move_to_their_reference`: `Text[fn:1] more.\n\n[fn:1] The *note*.` → the paragraph holds `Footnote` (child `Para` with `Strong`), and no top-level paragraph holds `The`; an inline `[fn:: anon]` gives a `Footnote`; `[fn:missing]` stays literal text.
  - `caption_toc_and_scene_breaks`: `#+CAPTION: A table` above a table → `Figure[Table, Caption]`; `#+TOC: headlines 2` → `TocHere(2)`; `#+OPTIONS: toc:nil` → `Toc::Off`; a paragraph `* * *` → `Rule`.
  - `headings_keep_tags_props_and_src`: `* Jobs :part:\n:PROPERTIES:\n:ORG: Acme\n:END:\nBody` → the heading has `tags == ["part"]`, `props` contains `("ORG", "Acme")`, `src` starts at 0, and no node's text contains `:PROPERTIES:`. Two headings with `:ID: same` get distinct anchors, and `[[id:same]]` links to the first. A `#+TO: SECRETTO` inside a `:noexport:` subtree is not in `meta`.
  - `meta_words_and_template`: `#+TITLE: T\n#+TO: A\n#+TO: B\n#+EXPORT_TEMPLATE: novel\n#+INCLUDE: x\nOne two three.` → `meta` has both `TO` entries in order and no `INCLUDE`, `template == Some("novel")`, `words == 3`; a file with no `#+TITLE` has `title == ""` and `stem` the stem.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(ir)'`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement; `dump` writes `Footnote` as `[fn <n>]` plus the `FN` lines (so the golden still passes) and ignores the other new fields.
- [ ] **Step 4:** Run `cargo nextest run -p org-export -p org-fixtures --profile task` and `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): footnotes, figures, TOC, scene breaks, heading tags and properties, metadata in the IR`.

### Task 5: org-export — the template registry and HTML

**Files:**
- Create: `crates/org-export/src/{template,html}.rs`, `crates/org-export/tests/it/formats.rs` (+ `mod formats;`)
- Modify: `crates/org-export/src/lib.rs` (`Format`, `FORMATS`, `Assets`, `build`, `suggested_name`), `crates/org-export/Cargo.toml` (`toml`, already in the lock at 0.8)

**Interfaces:**
- Consumes: `ir::*`.
- Produces: `DocKind`, `Tokens`, `PageSize`, `TypstSrc`, `Template`, `builtins`, `builtin`, `user_template`, `guess_kind`, `API_VERSION`, `Format`, `FORMATS`, `Assets`, `build` for `Html` (the Markdown arm comes in Task 5b, the DOCX and EPUB arms in Task 6, the PDF arm in Task 7a), `template::materialise`, `html::escape_html`, `html::to_html_fragment(root: &Node, xhtml: bool) -> String`, `suggested_name` (Shared interfaces).
  - `template.rs` replaces the old `theme.rs`: export font families are named only here. `Tokens` is ezwrite's `designs::Spec` plus `numbered`, `accent`, `page_numbers`, `max_width_em`. This task registers the five batch-1 entries (`document`, `article`, `novel`, `manuscript`, `resume-classic`) with their tokens, kinds and formats, and `TypstSrc::Builtin("")` until Tasks 7a-7d fill each design. `user_template` parses `template.toml` (`label`, `kind` as a `DocKind` id, `page` as `"letter"|"a4"|"6x9"|"<w>x<h>pt"`, `api`, and optionally `formats`), refusing `api` other than `1` ("written for a newer emacsnext") and a missing `template.typ`. It also parses `template.typ` with `typst::syntax::parse` and refuses a source with syntax errors (the first error's message). A manifest with no `formats` means all five formats, with PDF as the default format.
  - `guess_kind(e)`: `Letter` if `meta` has `TO`; `Resume` if two or more level-2 headings carry a `DATES` or `ORG` property; `Novel` if there are three or more level-1 headings and `words >= 20_000`; else `Document`.
  - `template::materialise(e: &Export, kind: DocKind) -> Export` (crate-private). `build` applies it to every format except PDF, which reads props and `meta` through the hooks.
    - Resume: a `Para` with the contact line at the top (`EMAIL`, `PHONE`, `ADDRESS`, `WEBSITE`, `LINKEDIN`, joined by ` · `), and after each level-2 entry heading a `Para` of `ORG · LOCATION · DATES` (those present).
    - Manuscript: the contact block lines and `about N words` at the top.
    - Other kinds: unchanged.

    Markdown uses `t.kind` for this only. Without it a DOCX or HTML resume would silently drop every employer and every date.
  - `html_document(e, t, a)` is ezwrite's page with CSS generated from `t.tokens` (fonts as a stack, `"EB Garamond", Georgia, serif`), `numbered` → CSS counters for h1-h3, and a `table` rule. The title block prints `title` (none when empty), `SUBTITLE`, `AUTHOR` and `DATE` from `meta`. The `<title>` element is the title, or the stem when the title is empty.
- HTML copies `render` from ezwrite's `html.rs` and adds arms for: `Table`/`Row`/`Cell` (`<table><thead>`/`<tbody>`, `th`/`td`); `Underline` (`<u>`), `Verse` (lines with `<br>`), `Center` (`<div class="center">`), `Descriptive`/`Term` (`<dl><dt><dd>`); `Example` (`<pre>`), code `lang` (`class="language-x"`); `Raw("html")` verbatim (other `Raw`s dropped); heading `id="anchor"`, `Link(Anchor)` → `#anchor`, `Link(File)` with `.org` → `.html`, and `Link(LinkTo::None)` → children only; `Footnote` → a numbered `<sup><a href="#fn-n" id="fnref-n">n</a></sup>` with the notes in a `<section class="footnotes">` at the end; `Figure`/`Caption` → `<figure>`/`<figcaption>`; `Rule` → `<hr>`; `TocHere(n)` and `Toc::Depth(n)` → a `<nav>` list of headings to depth `n` (`Default` → the template's default). Images stay references (`<img src>` as written); `width` from `props`. Levels above 6 render as `h6`.

- [ ] **Step 1: Write the failing tests** (`tests/it/formats.rs`):
  - `html_escapes_and_renders_tables`: prose with `<script>`, `&`, `"` and a NUL appears escaped (NUL → U+FFFD). A two-column table gives `<th>` and `<td>`, and a `Raw("latex")` block is absent. A src language `x")#read("/etc/passwd` and a heading `CUSTOM_ID` of `a"><b` appear only escaped (in `class` and `id`/`href`). A `meta` `SUBTITLE` of `<b>` appears escaped. An export with an empty title and stem `notes` has `<title>notes</title>`.
  - `footnotes_render_as_notes`: the `footnotes` fixture's HTML has one `fnref-1` link and a footnotes section holding the definition text.
  - `templates_change_css_not_text_and_user_api_checked`: `document` and `article` HTML share one `<body>` and differ in `<style>`; `user_template` with `api = 2` → `Err` naming the version; `user_template` with a `template.typ` that has a syntax error → `Err` with the message; a manifest with no `formats` gives all five and PDF as default; `guess_kind` of a file with two `#+TO:` lines → `Letter`. A resume-shaped inline document (`** Engineer` with `:ORG: Acme` and `:DATES: 2020-2024`), rendered as `resume-classic` HTML, contains `Acme` and `2020-2024` and no `:ORG:`.
  - `suggested_name_is_safe`: `"a/b:c?"` with Pdf → `"abc.pdf"`; `""` → `"export.md"`.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(formats)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the tests and `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): the template registry and HTML from the IR`.

### Task 5b: org-export — Markdown

**Files:**
- Create: `crates/org-export/src/markdown.rs`
- Modify: `crates/org-export/src/lib.rs` (the `Markdown` arm of `build`), `crates/org-export/tests/it/formats.rs`

**Interfaces:**
- Consumes: Task 5's `build`, `materialise`, `to_html_fragment` (for the test's skeleton).
- Produces: `build(.., Markdown, ..)`, which ignores `a` and reads `t.kind` only for `materialise`.
  - Markdown (new) writes CommonMark plus GFM pipe tables: ATX headings (`min(level, 6)` hashes); `*`/`**`/`~~`; backtick spans (fence length beyond the longest run inside); fenced code (fence longer than any backtick run in the body, `lang` kept), and example blocks as fenced `text`; `> ` quotes, verse lines ending in a backslash; `- `/`1. ` lists, a descriptive term as `**term**: `; `Raw("markdown"|"md")` verbatim; underline as plain text (no Markdown underline; KNOWN in a comment); footnotes as `[^n]` with `[^n]: text` definitions at the end (GFM); a figure's caption as an italic paragraph after it; text escaped per Global Constraints, `|` escaped in cells.

- [ ] **Step 1: Write the failing tests** (`tests/it/formats.rs`):
  - `markdown_round_trips_through_commonmark`: for the `blocks`, `inline`, `lists` and `tables` golden fixtures, render Markdown, parse it with `pulldown-cmark` (dev-dependency, tables and footnotes on) back to HTML, and compare its block-and-text skeleton to our HTML's. Both pass through one small normaliser in the test: tags h1-h6, p, li, pre, blockquote, th, td, plus text, with whitespace collapsed. They must be equal. Also, a paragraph that starts `1. ` or `# ` in Org text stays a paragraph.
  - `markdown_footnotes`: the `footnotes` fixture's Markdown has `[^1]` and `[^1]: `.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(markdown)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the tests and `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): Markdown from the IR`.

### Task 6: org-export — zip, DOCX and EPUB

**Files:**
- Create: `crates/org-export/src/{zip,docx,epub}.rs`
- Modify: `crates/org-export/src/lib.rs`, `crates/org-export/tests/it/formats.rs`

**Interfaces:**
- Consumes: Task 5's `escape_html`, `to_html_fragment`, `Tokens`, `Assets`, `materialise`.
- Produces: `build` for `Docx` and `Epub`, without footnotes or images (Task 6b). `zip.rs` is ezwrite's, unchanged (store-only, fixed 1980 timestamps, `crc32fast`).
  - `docx.rs` is ezwrite's, with these changes: `styles_xml(tokens)` takes the template's tokens (font, half-point size, `w:line = round(240 × line_height)`, the indent in twips, `w:jc="both"` when justified); a table becomes a real `w:tbl` (`w:tr`/`w:tc`/`w:p`, header row bold); headings above 6 become `Heading6`; a verse line gets `w:br`; a link is its text, underlined; a `Caption` is a `Caption`-styled paragraph.
  - In `to_html_fragment(xhtml: true)` (EPUB) `Raw("html")` and `#+HTML:` are dropped, so the XHTML stays well formed.
  - `epub.rs` is ezwrite's, with chapters split at each relative level-1 `Heading` (the text before is chapter 0, titled with the document title, or the stem when the title is empty). The nav uses the heading's plain text, the stylesheet comes from the template's tokens, the identifier is `urn:emacsnext:<blake3 of source path and title, hex>` (no clock), `dc:title` is the title (the stem when the title is empty), and the language is `#+LANGUAGE` or `en`. A footnote reference and an image are written as plain text and alt text here; Task 6b makes them real.

- [ ] **Step 1: Write the failing tests:**
  - `docx_and_epub_parts_are_well_formed`: unzip with a tiny reader in the test (local headers only, store method). Every `.xml`/`.xhtml`/`.opf` part parses with `roxmltree`, and EPUB's first entry is `mimetype` holding `application/epub+zip`. The resume-shaped document from Task 5's templates test, built as DOCX, has `Acme` in `word/document.xml`.
  - `exports_are_deterministic`: two builds of the same `Export` and `Assets` give identical bytes for every format.
  - `private_text_absent_from_every_format`: for the `noexport_and_comment` fixture, no format's bytes contain any of the marker words planted in that fixture (`SECRETNOEXPORT`, `SECRETDRAWER`, `SECRETCOMMENT`, `SECRETLOGBOOK`, `SECRETFOOTNOTE`). For PDF this joins `pdf::page_texts` once Task 7a lands; until then the test covers Markdown, HTML, DOCX and EPUB, and Task 7a adds PDF to it.
  - `epub_chapters_at_level_one`: a file with text, then `* A`, `** A1`, `* B` gives three XHTML chapters (opening, A, B), and the nav lists A and B.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(formats)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the tests and `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): DOCX and EPUB from the IR (ezwrite's writers; template tokens)`.

### Task 6b: org-export — notes and images in DOCX and EPUB

**Files:**
- Modify: `crates/org-export/src/{docx,epub}.rs`, `crates/org-export/tests/it/formats.rs`

**Interfaces:**
- Consumes: Task 6's writers; `Assets`; `typst::visualize::RasterImage` (pixel sizes; `org-export` already depends on `typst`).
- Produces:
  - Word footnotes: `word/footnotes.xml`, its relationship and content-type entries, and `w:footnoteReference`.
  - EPUB endnotes: `notes.xhtml`, a last chapter with back links.
  - Embedded images: in DOCX, `word/media/` with a `w:drawing` sized from the raster's pixel size (`typst::visualize::RasterImage`); an SVG uses `width` from `props`, else the text width. In EPUB, `OEBPS/images/`, listed in the OPF with their media type. An `Image` whose bytes are not in `Assets` stays its alt text.

- [ ] **Step 1: Write the failing tests:**
  - `images_embed_only_from_assets`: a document with `[[file:a.png]]` and `[[file:b.png]]`, `Assets` holding a 2 × 2 PNG for `a.png` only → DOCX and EPUB each contain exactly one media entry, and `b.png`'s alt text appears.
  - `docx_and_epub_notes`: with the `footnotes` fixture, `word/footnotes.xml` holds the definition's text and `word/document.xml` has a `w:footnoteReference`; `notes.xhtml` holds the definition's text and has a back link to the reference. Every part still parses with `roxmltree`.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(images_embed) | test(docx_and_epub_notes)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the tests and `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): footnotes and images in DOCX and EPUB`.

### Task 7a: org-export — PDF through Typst: the world, API v1 and the engine

**Files:**
- Create: `crates/org-export/src/pdf/{mod,markup,preview}.rs`, `crates/org-export/typst/{en.typ,document.typ}`, `crates/org-export/fonts/` (ezwrite's 12 TTFs plus the fonts the minimal `document.typ` needs), `crates/en-app/licenses/` (one OFL text per bundled family, `typst-Apache-2.0.txt`), `crates/org-export/tests/it/pdf.rs` (+ `mod pdf;`)
- Modify: `crates/org-export/{Cargo.toml, src/lib.rs, src/template.rs}` (`sample_assets`), `crates/org-export/tests/it/formats.rs` (PDF joins `private_text_absent_from_every_format`)

**Interfaces:**
- Consumes: `ir::*`, `Template`, `Assets`.
- Produces: `pdf::{Document, document, page_texts, Rendered, Mark}` and `build` for `Pdf` (Shared interfaces), the Typst API v1 that every template, built-in or user, is written against, and `sample_assets`.
  - `mod.rs` is ezwrite's `MemWorld`, widened: it serves exactly the generated `main.typ`, `en.typ`, the template's files (`template.typ` and, for a user template, its other files under their relative names) and `assets/<n>.<ext>` for each image in `Assets`. Every other file id, every package (`@preview/...`) and the date are denied. Shared fonts in a `OnceLock`.
  - `document`, `render_page` and `to_pdf` (so `build(.., Pdf, ..)` too) each run inside `catch_unwind` (`guarded`), returning `Err("Typst failed: …")` on a panic. Each compile runs on a thread with a 16 MB stack (architect-1 m17).
  - **API v1** (`en.typ`, documented in its header comment; the user-template doc in Task 10f quotes it): `main.typ` is generated as `#import "en.typ": *` · `#import "template.typ" as tpl` · `#let hooks = en-hooks(tpl)` (the defaults, overridden by any of the same names `tpl` defines) · `#show: tpl.template.with(doc)` · the body. `doc` is a dictionary: `title`, `stem`, `author`, `language`, `words`, `toc` (`"default"`, `"off"` or a depth), `meta` (key → array of values), `kind`. The body calls only standard Typst elements (`heading` via the hook, `par` text, `list`, `enum`, `terms`, `table`, `figure`, `image`, `footnote`, `quote`, `raw`, `link`, `outline` via the hook) and these hooks, each with a default in `en.typ`: `section(info, body)` (`info`: `level`, `title` content, `tags` array, `props` dictionary, `anchor` string, `numbered` bool; the default sets a `heading` with `label(anchor)` then `body`), `scene-break()`, `epigraph(body)` (a `Quote` that is the first block of a level-1 section), `toc(depth)`. A template's `template(doc, body)` sets pages, fonts and the title block, and must keep `heading` elements for `outline` to work. `en.typ`'s header says that a `section` override must keep a `heading` with `label(info.anchor)`, or anchor links fail to compile (a link to a missing label fails the whole compile). `info.numbered` is false when `UNNUMBERED` is `t` or the tags hold `frontmatter`/`backmatter`. The PDF metadata title is `title`, or `stem` when the title is empty.
  - Before each block and heading, the body emits `#metadata(<src start>) <en-src>`; `Document::marks()` queries them (with the enclosing heading's level, title and anchor) so the reader can map pages to the source (Tasks 10d-10e). A heading's mark comes from the heading's own location (its label), not from a preceding `metadata`, since a chapter's `pagebreak` would leave a preceding mark on the previous page. A block's `metadata` goes inside the block's content, at its start, never between paragraphs, where it could disturb first-line indents.
  - `markup.rs` is ezwrite's `esc`/`string_lit`/`block`/`inline`, plus: the `esc` rule for a digit run and `.` at the start of a line (Global Constraints). `"`, `'` and `...` are **not** escaped: Typst's smart quotes and dashes follow `#+LANGUAGE` (design, typography), but `--` and `---` are escaped unless the template's tokens ask for them as dashes (Org's `-:nil`). `Table` → `#table(columns: n, table.header(..), ..)`; `Underline` → `#underline[..]`, `Verse` → lines with `#linebreak()`, `Center` → `#align(center)[..]`; `Descriptive` → `#terms(..)`, `Example` → `#raw(block: true, ..)`; a code block's language only as `lang: string_lit(..)`; `Link(Web)` → `#link("..")[..]`, an anchor link → `#link(label(string_lit(..)))[..]` when the anchor is in the export, else its text; `Footnote` → `#footnote[..]`; `Figure` → `#figure(.., caption: [..])`; `Image` in `Assets` → `#image("assets/<n>.<ext>", width: ..)` (width from `props` as pt or %), else its escaped alt text; `Rule` → `#(hooks.scene-break)()`; `TocHere(n)` → `#(hooks.toc)(n)`.
  - `Document` is ezwrite's preview (`page_count`, `page_size_pt`, `render_page`, `to_pdf`, with title, author and language set in the PDF's metadata) plus `marks`.
  - **Document** (`document.typ`): a minimal working look so the engine can be tested (a plain page, a font, a title block when the title is not empty, page numbers). The design pass is Task 7b.
  - **Samples and their images:** every built-in sample's leading keyword block holds `#+EXPORT_TEMPLATE: <its id>`. A sample's images are small, made-up files in `crates/org-export/samples/images/` (`include_bytes!`), linked as `[[file:images/<name>]]`. `pub fn sample_assets(template_id: &str) -> Assets` (in `template.rs`) returns them. This task ships it with an empty table; each task that adds a sample with images adds its entries.
- [ ] **Step 1: Enable PDF.** The crates already build (Task 2 Step 0). Uncomment the `pdf` module and the `Pdf` arm in `build`.
- [ ] **Step 2: Write the failing tests** (`tests/it/pdf.rs`):
  - `typst_syntax_in_prose_is_literal`: a paragraph `#import "@preview/x:1.0.0": *` and `#read("/etc/passwd")` and `$x$ @ref <lbl>` compiles without error, and `page_texts` contains `#import` and `#read` literally. A verse line `1. x` stays literal text (not an enum), and a src block with language `x")#read("/etc/passwd` compiles with `#read` absent from any error.
  - `world_serves_only_its_files`: a user template (built with `user_template`) whose `template.typ` calls `read("/etc/passwd")`, and one that imports `@preview/x:1.0.0`, each give `Err` (no panic); one that reads its own `parts/a.typ` compiles. An image whose bytes are not a valid image gives a compile error the caller can show, not a panic.
  - `preview_document_is_the_pdf`: `document(e, t, a)?.to_pdf()` == `build(e, Pdf, t, a)`, and `render_page(0, 1.0)` has the page's size in pixels.
  - `marks_rise_and_headings_land_on_their_page`: two headings with a `pagebreak` between them: the `marks()` offsets rise, and the second heading's mark is on page 1.
- [ ] **Step 3:** Run `cargo nextest run -p org-export --profile task -E 'test(pdf)'`. Expected: FAIL.
- [ ] **Step 4:** Implement; add PDF to `private_text_absent_from_every_format`.
- [ ] **Step 5:** Run the tests and `tools/gate.sh`. Expected: PASS, `gate: passed`.
- [ ] **Step 6:** Commit `feat(export): PDF through Typst — the sandboxed world, API v1 and the engine`.

### Task 7b: org-export — the Document and Article templates

**Files:**
- Create: `crates/org-export/typst/article.typ`, `crates/org-export/samples/{document,article}.org`, `crates/org-export/samples/images/` (the article sample's images), fonts and licence texts they need
- Modify: `crates/org-export/typst/document.typ`, `crates/org-export/src/template.rs` (`sample_assets("article")`), `crates/org-export/tests/it/pdf.rs`

**Interfaces:**
- Consumes: Task 7a's API v1 and `sample_assets`.
- Produces: the designed `document` built-in and the `article` built-in, with their samples.
  - **Document** (`document.typ`, `samples/document.org`): the plain, clean general-purpose look (A4/Letter per `#+LANGUAGE` region is the builder's call; title block, page numbers, a contents when `toc` asks), designed to the quality bar. The sample is made up, shows every IR node once, and is commented with `#` lines saying which keyword or tag does what.
  - **Article** (Blog's successor): single column, generous measure, title, subtitle, byline, date, pull quotes (a `Quote` tagged by `#+ATTR_ORG: :pull t` is the builder's call), footnotes, captioned images.
  - Each is designed against a named reference the builder collects (a clean report or document; a good magazine long-read) and the report names them. Samples are made up, commented, and show off every feature listed in the design's "Sample documents" section.
- [ ] **Step 1: Write the failing tests** (`tests/it/pdf.rs`):
  - `document_sample_compiles_with_its_page_size`: `document`'s sample compiles; page 0's size is the template's `PageSize`; `page_texts` contains the sample's first paragraph's words; `marks()` is non-empty and its `src` offsets rise. For every `builtins()` entry with a sample, `org_to_ir(sample).template == Some(id)`.
  - `article_sample_compiles`: the sample compiles in `article` with the template's page size; `page_texts` holds the sample's marker phrases (title, a footnote's text, a caption). Compiled with `sample_assets("article")` it reports no missing image (every `Image` src in its IR is a key of `Assets.images`).
  - `novel_retypeset_time` (`#[ignore]`, release, `--full`): the IR of `org_fixtures::novel(100_000, 1)` compiled in `document`, three runs; print the median and page count. Budget: median under 10 s on this machine. **If it misses, stop and report** (`board.sh wait`) rather than cap the reader: the user chose a live whole-book reader ("1b").
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(pdf)'`. Expected: FAIL.
- [ ] **Step 3:** Implement. Run `novel_retypeset_time` once and put its number in the report.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): the Document and Article templates with their sample documents`.

### Task 7c: org-export — the Novel template

**Files:**
- Create: `crates/org-export/typst/novel.typ`, `crates/org-export/samples/novel.org`, fonts and licence texts it needs
- Modify: `crates/org-export/src/template.rs`, `crates/org-export/tests/it/pdf.rs`

**Interfaces:**
- Consumes: Task 7a's API v1.
- Produces: the `novel` built-in with its sample.
  - **Novel**: book interior on 6 × 9 in pages; serif text, justified, first-line indents; a chapter opening per level-1 section (new page, sink, number in words or figures, a small-caps lead-in or drop cap); `:part:` level-1 sections are part pages with their children as chapters; `:frontmatter:` sections before chapter one, unnumbered; `:backmatter:` after; the scene-break ornament; running heads (author on the left, title on the right) and page numbers, none on chapter openings; a title page, copyright and dedication from the front matter; contents when `toc` asks.
  - Designed against a named reference the builder collects (a well-set trade paperback interior), which the report names. The sample is made up, commented, and shows off every feature listed in the design's "Sample documents" section.
- [ ] **Step 1: Write the failing tests:**
  - `novel_sample_compiles`: the sample compiles in `novel`; page 0's size is 432 × 648 pt; `page_texts` holds the sample's marker phrases (title, a footnote's text, the dedication).
  - `novel_chapters_start_pages_and_scene_breaks_show`: in `novel`'s sample, each chapter's title is the first text of its page (by `marks()` and `page_texts`), the scene-break ornament's text appears where `* * *` stands, and the dedication's page precedes chapter one's.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(pdf)'`. Expected: FAIL.
- [ ] **Step 3:** Implement. Rerun `novel_retypeset_time` with `novel` and report it.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): the Novel template with its sample document`.

### Task 7d: org-export — the Standard manuscript and Resume templates

**Files:**
- Create: `crates/org-export/typst/{manuscript,resume-classic}.typ`, `crates/org-export/samples/{manuscript,resume-classic}.org`, fonts and licence texts they need (a resume adapted from an MIT Typst Universe template ships its notice in `crates/en-app/licenses/`)
- Modify: `crates/org-export/src/template.rs`, `crates/org-export/tests/it/pdf.rs`

**Interfaces:**
- Consumes: Task 7a's API v1.
- Produces: the `manuscript` and `resume-classic` built-ins with their samples.
  - **Standard manuscript** (Shunn): Letter, 1 in margins, 12 pt Courier-like or Times-like, double spaced; the contact block (`#+AUTHOR`, `#+ADDRESS`, `#+PHONE`, `#+EMAIL`) top left and "about N words" top right (`doc.words` rounded as Shunn says); the title halfway down page one; header `Surname / Title / page` from page 2; `#` centred for a scene break; "END" at the close.
  - **Resume, classic**: `#+TITLE` is the name; `#+EMAIL`, `#+PHONE`, `#+ADDRESS`, `#+WEBSITE`, `#+LINKEDIN` form the contact line; level-1 sections; a level-2 heading under a section is an entry (title = role or degree; `ORG`, `LOCATION`, `DATES` props fill the entry line; body or list = detail); a section whose body is a plain list renders as a skills list. Adapting an MIT Typst Universe design (pinned to Typst 0.15.1, no `@preview` import left) or an own design is the builder's call; the report says which and why.
- [ ] **Step 1: Write the failing tests:**
  - `manuscript_sample_has_shunn_marks`: page 0's text has the contact block and `words`; page 1's text starts with `<Surname> / <Title> / 2`; the last page ends with `END`; a scene break is a lone `#`.
  - `resume_sample_entries_show_org_and_dates`: the sample's first entry's role, `ORG` and `DATES` text appear on page 0, and no `:ORG:` or `:PROPERTIES:` text appears anywhere.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(pdf)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Report the release `en-app` size with all batch-1 fonts.
- [ ] **Step 5:** Commit `feat(export): Standard manuscript and Resume templates with their sample documents`.

## Part B — the app

### Task 8: en-ext and en-app — export and reader commands, keys and the snapshot

**Files:**
- Create: `crates/en-app/src/export_job.rs`
- Modify:
  - `crates/en-ext/src/lib.rs` (the Shared interfaces' command table and the `EXPORT_PREVIEW` context);
  - `crates/en-app/{Cargo.toml (org-export, image), src/lib.rs, src/commands.rs, src/menu_bar.rs}`.

**Interfaces:**
- Consumes plan 10's interfaces: `OrgEditor::{text(cx), version(cx), path(cx), buffer(), narrowed_heading(cx)}` and the buffer's `FileState` (keyed by path; `lossy`); `AppData::write`.
- Produces:
  - `export_job::{ExportSnapshot, snapshot_of, start_dir, choose_template}`, and the app data files `export-dirs.json` (`remember_dir(data, source, folder)`) and `export-templates.json` (`remember_template(data, source, id)`, `remembered_template(data, source) -> Option<String>`);
  - the command rows. Commands run to a stub echo ("Export: next task") until Tasks 9-10h wire them.
  - Lossy → `Err("Not UTF-8: export is off for this file")`. No path (an untitled buffer) → the stem `"untitled"`, and the source is the start folder's `untitled.org` (never written).
  - `start_dir` is the remembered folder if it still exists, else the source's parent; for an untitled buffer, the index root, else the home folder.
  - `choose_template(e, remembered, all)`: `all` is the built-ins first, then the loaded user templates. The order is `e.template` if it names one of `all`, else `remembered` if it does, else the first **built-in** of `guess_kind(e)`, else `document`. A user template is used only when named or picked. A user template that failed to load is never in `all`.

- [ ] **Step 0: Plan 10 first.** Plan 10 through Task 2b (`OrgEditor` reads and writes through its `Buffer`) must be on `main`, and `main` merged into this branch. If it is not, `board.sh wait` this issue: "Needs plan 10 Task 2b (#270) on main".
- [ ] **Step 1: Write the failing tests:**
  - `keys_clean_in_every_preset` (en-ext): `no_conflicts`, `no_shadowing` and `no_prefix_clash` for all presets, after the rows are added. The command ids exist, and no Windows row starts with `ctrl-x`/`ctrl-c`.
  - `snapshot_scope_and_refusals` (en-app, pure): narrowed `Some(3)` → `Scope::Subtree(3)`, `None` → `File`; lossy → the echo text; the text is a copy.
  - `choose_template_order`: keyword beats remembered beats guess; an unknown keyword falls through to remembered; nothing → `document`.
  - `start_dir_prefers_remembered_existing_folder`: TempDir. A remembered existing folder wins; a removed one falls back to the parent; the round-trips through `export-dirs.json` and `export-templates.json` keep the mappings.
- [ ] **Step 2:** Run `cargo nextest run -p en-ext -p en-app --profile task -E 'test(keys_clean) | test(export_job)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): export and reader commands in all three presets; the export snapshot`.

### Task 9: en-app — the export flow: assets, build off-thread, pick, confirm, write, echo

**Files:**
- Create: `crates/en-app/src/{export_run,export_assets}.rs`, `crates/en-app/tests/it/export_run.rs` (+ `mod export_run;`)
- Modify: `crates/en-app/src/{workspace,commands}.rs`

**Interfaces:**
- Consumes: Task 8; `org_export::{org_to_ir, build, suggested_name, Format, Template, Assets}`; `org_store::{check_export_target, write_export, Replace, ExportWriteError}`; `cx.prompt_for_new_path(&Path, Option<&str>)`.
- Produces:
  - `export_assets::collect_assets(e: &Export, source: &Path) -> (Assets, Vec<String> /* srcs not loaded, with the reason */)`, run on `background_spawn`: each `Image` src is resolved like Org's `file:` link (relative to the source's folder; absolute allowed), read only if its extension is `png`, `jpg`, `jpeg`, `svg` or `gif` (ASCII case-insensitive) and its first bytes match that format (PNG `89 50 4E 47 0D 0A 1A 0A`; JPEG `FF D8 FF`; GIF `GIF87a`/`GIF89a`; SVG: valid UTF-8 with `<svg` in the first 1 KiB), otherwise it is not loaded ("not an image"); it is a regular file (`metadata`, symlinks followed), at most `IMAGE_MAX_BYTES` (20 MiB), and the running total stays under `ASSETS_MAX_BYTES` (200 MiB). Read-only; nothing else is opened.
  - `export_run::export(ws, format, window, cx)` and a testable seam `ExportRun` (a state machine: `Idle → Building → Picking → Confirm { path, disk } → Writing → Done(Result<PathBuf, String>)`), with `PathPicker`, a trait the app implements with the GPUI dialog and tests implement with a fixed path. The template is `choose_template` for the tab's file (Task 8); the format offered first is the template's `default_format`.
  - Order: 1. snapshot; 2. pick the path (start dir and suggested name, `suggested_name(title or stem, format)`); 3. `check_export_target` on the background executor; 4. if it exists, `Confirm` (the bar in the source tab: "`x.pdf` exists. Replace it?", buttons Replace / Cancel, `C-g` cancels); 5. assets and build; 6. `write_export`, all off the UI thread; 7. remember the folder; 8. echo `Exported <name> (<Format label>, <Template label>) to <folder>`, plus ` — N images not found` when some were not loaded.
  - Errors echo the variant in words. `Exists` from the no-replace rename goes back to `Confirm` with the new disk. Only one run per workspace at a time: a second command while one runs echoes "An export is running".

- [ ] **Step 1: Write the failing tests** (`#[gpui_kit::test]`, TempDir root, fixed picker):
  - `exports_narrowed_subtree_to_markdown`: open `a.org` (a TempDir copy), narrow to `** Two`, run `app::export_markdown` with the picker returning `out.md`. `out.md`'s bytes are `build(org_to_ir(doc, Subtree(i)), Markdown, ..)`, `a.org`'s bytes and mtime are unchanged, and the echo names `out.md`.
  - `existing_target_asks_then_replaces`: `out.html` exists. The run stops at `Confirm` with nothing written. Cancel → file unchanged. Run again and press Replace → new bytes.
  - `refusals_echo_and_write_nothing`: the picker returns `a.org` → echo "Export never writes an Org file" and no write. A lossy tab → the Task 8 echo, and the picker is never called.
  - `unsaved_edits_are_exported_and_buffer_stays_dirty`: type `NEWWORD` into the open tab (no save), export HTML. The output contains `NEWWORD`, the tab is still dirty, and `a.org` on disk has no `NEWWORD`.
  - `assets_load_only_images_under_the_caps`: links to `pic.png` (a real PNG), `fake.png` (a text file holding `SECRETIMAGE`), `secret.txt`, `big.png` (21 MiB, `// gate: allowed`) and `missing.png`. `Assets` holds only `pic.png`; the other four are in the not-loaded list with their reasons.
- [ ] **Step 2:** Run `cargo nextest run -p en-app --profile task -E 'test(export_run)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed` (the `export-door` stage sees `write_export(` only in the allowed files).
- [ ] **Step 5:** Commit `feat(app): export flow — images, off-thread build, replace confirm, one door`.

### Task 10a: en-app — the reader's pure model

**Files:**
- Create: `crates/en-app/src/export_preview_model.rs` (pure, no GPUI; tests inline)

**Interfaces:**
- Consumes: `org_export::{Template, pdf::Mark}`, `org_core::{Document, subtree_range}`; ezwrite's `print_preview.rs` (`Serial` → `Gen`, `accept`, `fit_scale`, `PageCache` keyed by page).
- Produces: `Gen`, `PreviewModel<T>`, `Zoom`, `cap_scope`, `visible_pages`, `place_of`, `anchor_at`, `source_at` and the constants (Shared interfaces).
  - `visible_pages(scroll_top, pane_h, page_h_px: &[f32], gap) -> Range<usize>`, with one page either side.
  - `Zoom::{step_in, step_out}` walk `ZOOM_STEPS`; `Zoom::scale(page_w_pt, page_h_pt, pane_w, pane_h) -> f32` gives `FitWidth`/`FitPage`/`Scale` in px per pt.
  - `place_of(marks, anchor) -> Option<(usize /* page */, f32 /* y pt */)>`; `anchor_at(marks, page, y) -> Option<String>` (the last heading mark at or before the point); `source_at(marks, page, y) -> Option<usize>` (the last mark at or before the point).
- Before writing the constants, read `tools/gate.sh`'s plan 8 stray-constant grep. If `PREVIEW_DEBOUNCE_MS`'s `from_millis(` line would match it, put the constant where plan 8 put the autosave and draft timers, and say where in the report.

- [ ] **Step 1: Write the failing tests:**
  - `stale_generation_dropped`: `bump` twice. Then `land_doc(old)`, `land_page(old)` and `land_thumb(old)` store nothing; the current generation's results land.
  - `cache_evicts_oldest_and_close_releases`: 25 pages → one evicted (the first), returned for `drop_image`; a second `land_thumb` for one template returns the replaced image. `close()` returns all of them and later landings are dropped.
  - `scope_capped_at_heading_boundary`: `journal(3_500_000, 7)`, `File` → the range ends at a top-level heading's line start, at most 1,000,000 bytes, with `(shown, total)` counts matching the outline; `novel(150_000, 1)` (assert its length is under `PREVIEW_MAX_BYTES` first; keep the generator's words short) and a small file → the whole range and `None`.
  - `place_and_source_from_marks`: marks for three headings on pages 0, 2 and 5 → `place_of("h-2")` is page 2; `anchor_at(4, 100.0)` is the page-2 heading; `source_at` returns the last block's offset before the point.
  - `visible_pages_bounded_and_zoom_steps`: 500 pages of 800 px, a viewport of 900 px at scroll 40,000 → at most 4 pages around page 50; `Scale(1.0).step_in()` is `Scale(1.25)`, and `FitWidth` on a 600 px pane of a 612 pt page is about 0.98.
- [ ] **Step 2:** Run `cargo nextest run -p en-app --profile task -E 'test(export_preview_model)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): reader model — generations, page cache, scope cap, zoom, places`.

### Task 10b: en-app — the reader tab and its compile pipeline

**Files:**
- Create: `crates/en-app/src/export_preview.rs`, `crates/en-app/tests/it/export_preview.rs` (+ `mod export_preview;`)
- Modify: `crates/en-app/src/{dock,workspace,commands}.rs` (`TabContent::Preview(Entity<ExportPreview>)`; `app::export_preview` opens the reader for the current editor tab, or focuses the existing one for that source and scope)

**Interfaces:**
- Consumes: Tasks 7a-10a; plan 10's `Buffer` (observed), `OrgEditor::{narrowed_heading(cx), buffer()}`.
- Produces:
  - `ExportPreview { buffer: WeakEntity<Buffer>, view: WeakEntity<OrgEditor>, scope_kind, template: Template, model: PreviewModel<Arc<RenderImage>>, doc: Option<Arc<pdf::Document>>, marks: Vec<Mark>, missing_images: Vec<String>, updating: bool, tasks, .. }`, key context `ExportPreview`. It observes the buffer, so an edit from any view of the file reaches the debounce.
  - The title is `Reader: <stem>` (or `<stem> › <heading>`). The header (design's sketch) shows: Contents toggle, the template's label (the gallery is Task 10e), the format chip (`f` cycles the template's formats), zoom `−  100%  +`, "Export…" (Task 9's flow with the reader's template and format), an "updating…" mark while a compile runs, the cap bar when `cap_scope` cut, a "N images not found" note naming them, and one muted line: "Pages show the PDF; HTML, Word and EPUB use the same look." A compile error shows its text in place of the pages; the last good pages stay under it.
  - "Source closed" means the buffer is gone (the last results stay, Export is disabled).
- Work:
  - On open, and after `PREVIEW_DEBOUNCE_MS` of no buffer edits, `bump`, copy the text on the UI thread, then on `background_spawn`: `Document::parse`, cap, `org_to_ir`, `collect_assets`, `pdf::document` with the chosen template, `marks()`.
  - Each snapshot re-reads the scope from the view's current `narrowed_heading(cx)`, never from a headline index stored at open. If the view is gone, or its narrowing no longer matches the scope's kind, the header says "Narrowing changed: reopen the reader" and Export is disabled.
  - At most one Typst compile per reader is in flight. A debounce that fires during a compile replaces the one queued snapshot (the newest wins, at most one waits). After each compile lands, call `typst::comemo::evict(10)`.
  - Export from the reader rebuilds from a fresh, uncapped snapshot (Task 9).
  - Closing the tab calls `model.close()` and drops every task.
  - "Reader beside" (here and in Tasks 10h) means the next tab in the same pane until plan 10 Task 4a lands.

- [ ] **Step 1: Write the failing tests** (`#[gpui_kit::test]`, TempDir):
  - `opens_with_chosen_template_and_page_text`: `a.org` with `#+EXPORT_TEMPLATE: article`; run `app::export_preview`. After the background work runs, the tab exists, its template is `article`, `page_count() >= 1`, and `page_texts` holds the first paragraph.
  - `edit_recompiles_once_after_debounce`: type three characters 50 ms apart (test clock). Exactly one new generation starts after the debounce, `updating` is true until it lands, and the landed document holds the new text. With a compile held in flight (a test seam), three debounces start no second compile, and exactly one runs after it, on the newest text.
  - `narrowed_tab_previews_and_exports_subtree`: narrow to `** Two`, open the reader. `page_texts` lacks a word from `** One`, and `enter` (with the fixed picker) writes a PDF equal to the landed document's `to_pdf()`. Then insert a heading above `** Two`: the landed reader still holds `** Two`'s words and not the inserted heading's.
- [ ] **Step 2:** Run `cargo nextest run -p en-app --profile task -E 'test(export_preview)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): reader tab — live whole-scope compile, serial, bound to the buffer`.

### Task 10c: en-app — the reader's pages, zoom and paging

**Files:**
- Modify: `crates/en-app/src/export_preview.rs`, `crates/en-app/tests/it/export_preview.rs`

**Interfaces:**
- Consumes: Tasks 10a-10b; plan 8's `fx::drop_in`, `Motion::level`; `cx.drop_image`; `RenderImage::new(vec![image::Frame::new(img)])` with RGBA→BGRA as ezwrite's `to_image`.
- Work:
  - Pages scroll continuously in one `uniform_list`, centred on a neutral backdrop (from the palette; dark in dark themes), scaled by `Zoom::scale`; a page indicator `p. N / M` bottom right.
  - Keys in `ExportPreview`: zoom in/out, fit width, fit page; page down/up (Space/Shift+Space, PgDn/PgUp), first/last page (Home/End). Zoom re-rasters visible pages at the new scale; the old images stay until the new ones land.
  - Pages render on `background_spawn` only for `visible_pages`; at most one raster task runs, then takes the next missing visible page.
  - Landed images fade in with `fx::drop_in(.., 0.0, cx)`, skipped at `Level::Off`. Evicted images go to `cx.drop_image`. Closing the tab drops every image and task.

- [ ] **Step 1: Write the failing tests** (`#[gpui_kit::test]`, TempDir):
  - `paging_keys_move_by_page`: a 10-page document; `page_down` twice → the indicator says page 3; `last_page` → 10; `zoom_in` from 100% → 125% and the visible pages are re-requested at the new scale.
  - `close_drops_everything`: close the tab mid-compile. The late results are dropped, and `PreviewModel::cache` is empty.
  - `typing_with_preview_open_keeps_budget` (`#[ignore]`, release, `--full`): `journal(3_500_000, 7)` with the reader open (capped at 1,000,000 bytes), plan 4's typing measurement. The median is under 16 ms.
- [ ] **Step 2:** Run `cargo nextest run -p en-app --profile task -E 'test(export_preview)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): reader pages — visible-only rasters, zoom, paging, motion`.

### Task 10d: en-app — contents panel, remembered place, jump back, full window

**Files:**
- Modify: `crates/en-app/src/export_preview.rs`, `crates/en-app/tests/it/export_preview.rs`

**Interfaces:**
- Consumes: Task 10a's `place_of`, `anchor_at`, `source_at`; `Document::marks`; the existing zen command (`alt-enter`, #112); `AppData::write`.
- Produces: `reader-places.json` in app data: `{ "<source path>\t<template id>": { "anchor": "<anchor>", "zoom": "<fit-width|fit-page|1.25>" } }`, written when the tab closes or the window blurs, never per scroll.
- Work:
  - **Contents panel** (toggle `c`): the heading marks as an indented list; a click jumps to its page; the heading at the top of the view is marked.
  - **Place:** after every landed compile the view keeps the heading anchor that was at its top (`anchor_at` before, `place_of` after), so an edit above does not move the reader. On open, the remembered anchor and zoom for this file and template are restored.
  - **Jump back:** double-click on a page, or `o`, focuses the source editor at `source_at(page, y)` (block precision: the start of that block), unnarrowing nothing (inside a narrowed view the offset is inside its range).
  - **Full window:** the zen command, run while the reader is focused, hides the sidebar and tab bar as it does for an editor.

- [ ] **Step 1: Write the failing tests** (`#[gpui_kit::test]`, TempDir):
  - `contents_click_jumps_and_place_survives_edit_above`: a three-chapter file; click chapter 3 in the contents → the view's top page is chapter 3's; insert a paragraph in chapter 1 and let the compile land → the top heading is still chapter 3.
  - `place_is_remembered_per_file_and_template`: scroll to chapter 2, close the tab, reopen → chapter 2 at the top; `reader-places.json` has the key `<path>\tdocument`.
  - `jump_back_opens_the_source_at_the_block`: `o` with chapter 2's first paragraph at the top → the source editor is focused with its caret at that paragraph's start offset.
- [ ] **Step 2:** Run `cargo nextest run -p en-app --profile task -E 'test(export_preview)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): reader contents, remembered place, jump back, full window`.

### Task 10e: en-app — the template gallery and "Pin template in file"

**Files:**
- Modify: `crates/en-app/src/{export_preview,commands}.rs`, `crates/en-app/tests/it/export_preview.rs`

**Interfaces:**
- Consumes: `org_export::{builtins, DocKind}`, `PreviewModel::land_thumb`, `THUMB_PX_PER_PT`, `remember_template`, the buffer's splice path (`Document::edit` through plan 10's `Buffer`).
- Work:
  - **Gallery** (`t`, or a click on the template label): an overlay showing page 1 of this document in each template of the document's kind, with an "All templates" toggle, rendered at `THUMB_PX_PER_PT`. A thumbnail compiles a capped prefix of the document: up to the second level-1 heading, or about 20 KB, so a novel's gallery does not run N whole-book compiles. Thumbnails compile serially after the main compile and only while the gallery is open; each lands through `land_thumb` (stale dropped). Picking one re-typesets the reader in it and calls `remember_template`; the file is never touched.
  - **Pin template in file** (`app::export_pin_template`, M-x only): one splice through the buffer, one undo step. If the file has `#+EXPORT_TEMPLATE:`, its value is replaced; else a line `#+EXPORT_TEMPLATE: <id>` is inserted after the last keyword line of the leading keyword block (or at the top, after the BOM), with the file's newline. The buffer becomes dirty and is saved by the usual autosave; the reader re-typesets. In a narrowed view plan 6 drops splices outside the range, so the command echoes "Widen to pin the template" instead; it is refused in a Sample tab.
- [ ] **Step 1: Write the failing tests** (`#[gpui_kit::test]`, TempDir):
  - `gallery_lists_kind_and_pick_remembers`: a resume-shaped file → the gallery lists the `Resume` templates first; pick `document` → the reader's template is `document`, `export-templates.json` maps the file to it, and the file's bytes on disk are unchanged.
  - `pin_inserts_one_undoable_line`: a CRLF file with `#+TITLE: T\r\n` then text; `export-pin-template` with `novel` → the buffer has `#+TITLE: T\r\n#+EXPORT_TEMPLATE: novel\r\n` and nothing else changed; one undo restores the original text; running it again with `article` replaces the value, not a second line.
- [ ] **Step 2:** Run `cargo nextest run -p en-app --profile task -E 'test(export_preview)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): reader template gallery; pin template in file`.

### Task 10f: en-app — user templates

**Files:**
- Create: `crates/en-app/src/user_templates.rs`, `docs/user/templates.md`
- Modify: `crates/en-app/src/export_preview.rs`, `crates/en-app/tests/it/export_preview.rs`

**Interfaces:**
- Consumes: `org_export::user_template`, `API_VERSION`; the app data folder.
- Produces: `user_templates::load_all(data_dir: &Path) -> Vec<Result<Template, (String /* id */, String /* error */)>>`, run on `background_spawn` when a reader opens and when the gallery opens. Each `<data_dir>/templates/<id>/` folder is read: `template.toml`, `template.typ`, an optional `sample.org`, and every other regular file under the folder (relative names, `/`-separated), skipping anything whose canonical path leaves the folder (a symlink out), at most `USER_TEMPLATE_MAX_BYTES` (50 MiB) per template. Read-only; nothing is created (a missing `templates/` folder is an empty list). A user template's id never shadows a built-in (`user:<id>` when it would). Containment is decided against the canonical `<data_dir>/templates`:
  - a `<id>` entry that is itself a symlink is skipped with the error "linked template folders are not read";
  - a file is read only if its canonical path is under the canonical `<data_dir>/templates/<id>`.
- Work: user templates join the gallery under their kind, marked "yours"; one that fails to load or compile shows its error on its thumbnail and is never chosen by `choose_template`. `docs/user/templates.md` documents the folder, the manifest, API v1 (quoting `en.typ`'s header), and how a community template is adapted (no `@preview` imports).
- [ ] **Step 1: Write the failing tests** (`#[gpui_kit::test]`, TempDir data dir):
  - `user_template_appears_and_compiles`: a `templates/plain/` folder with a valid manifest and a `template.typ` → the gallery lists `plain`; picking it lands pages.
  - `bad_user_templates_never_default`: `api = 2`, a `template.typ` with a syntax error, and a symlink `templates/x/template.typ` → a file outside the folder (Unix) → none is chosen, each shows its error, and the outside file is never read. (Unix) `templates/y`, a symlink to a folder holding a valid template, is not loaded.
- [ ] **Step 2:** Run `cargo nextest run -p en-app --profile task -E 'test(export_preview)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): user templates from app data, API v1`.

### Task 10g: org-store — `Expect::Absent` never replaces [high-risk]

**Files:**
- Modify: `crates/org-store/src/lib.rs` (`save` with `Expect::Absent` publishes through `atomic::write_new`), `crates/org-store/tests/it/store.rs`, `tools/gate.sh` (the `export-door` stage also allows `write_new(` in `crates/org-store/src/lib.rs`)

**Interfaces:**
- Consumes: Task 1's `atomic::write_new`; `rename::rename_noreplace`.
- Produces: `save` with `Expect::Absent` writes through `atomic::write_new` (temp, fsync, `rename_noreplace`), so a file that appears between the check and the publish is never replaced. This also tightens every existing `Absent` caller (capture into a new file, Keep mine for a deleted file, a move into a new file; `saving.rs:131`, `file_bar.rs:113`, `capture_file.rs:266`, `outline_move.rs:737`): none of them may replace a file that appeared, and none needs a change beyond the following. `Expect::File` keeps `write_atomic`.
  - On `AlreadyExists`, `save` re-runs `verify`:
    - `Changed(l)` becomes `Conflict(Changed(l))`;
    - `Same` (a dangling symlink, or an entry the read cannot see) becomes `SaveError::Io("<name> is a link to a missing file; nothing was written")`, never `Conflict(Same)` (Keep mine would loop on it).

- [ ] **Step 1: Write the failing test** (`absent_save_never_replaces`, org-store, TempDir): `save` with `Expect::Absent` onto a path that exists → `Err(Conflict(_))` and the old bytes stay; onto a missing path → written, no temp left. A unit test in `atomic.rs`/`lib.rs` drives the publish step directly onto an existing file (no early check) → `AlreadyExists`, old bytes stay. (Unix) A dangling symlink at the path gives the `Io` error above, and the link is unchanged.
- [ ] **Step 2:** Run `cargo nextest run -p org-store --profile task -E 'test(absent_save)'`. Expected: FAIL.
- [ ] **Step 3:** Implement. Then run the existing capture, keep-mine and move tests: `cargo nextest run -p org-store -p en-app --profile task`.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(store): Absent saves never replace`.

### Task 10h: en-app — sample documents and "New from Template" [high-risk]

**Files:**
- Create: `crates/en-app/src/new_from_template.rs`, `crates/en-app/tests/it/new_from_template.rs` (+ `mod new_from_template;`), `docs/user/export.md`
- Modify: `crates/en-app/src/{commands,menu_bar}.rs`

**Interfaces:**
- Consumes: `Template.sample`; `org_export::sample_assets`; Task 10g's `Absent` save; `org_store::save`; `cx.prompt_for_new_path`; the read-only editor mode (`OrgEditor::read_only`).
- Produces:
  - **Help › Sample Documents** (`app::sample_documents`): a minibuffer pick of `builtins()` plus the loaded user templates that have a `sample.org`; it opens a read-only, path-less tab `Sample: <label>` holding the bundled text, with the reader beside it (the next tab in the same pane until plan 10 Task 4a lands) in that template. The Sample tab's reader uses `sample_assets(id)` instead of `collect_assets`. Save is refused ("A sample is read-only: use File › New from Template to make your own").
  - **File › New from Template…** (`app::new_from_template`): pick a template, then a new path (start folder: the index root; suggested name `<template id>.org`); a name without `.org` gets it; a path outside the index root is refused ("New files go inside your Org folder"), and so is a name the index ignores (a leading `.`, `#…#`, a trailing `~`); `org_store::save` with `Expect::Absent` writes the sample (newlines as written, LF); on `Conflict` the echo says "`x.org` exists; nothing was written". New from Template writes only the `.org` file (no new writer), and its echo adds "sample images are not copied" when the sample links any; its reader then lists them as not found. The new file opens with the reader beside it. Under `EMACSNEXT_WRITE_GUARD=1` the guard applies as for every save.
  - `docs/user/export.md`: the Org conventions per kind (design, "Org conventions per kind"), the template choice order, and pointers to the samples.
- [ ] **Step 1: Write the failing tests** (`#[gpui_kit::test]`, TempDir root, fixed picker):
  - `new_from_template_creates_once`: `novel` to `book.org` → the file's bytes equal the novel sample and it opens with a reader; running it again onto `book.org` → the conflict echo and the bytes are unchanged; a picked path outside the root → refused, nothing written; `.hidden.org` → refused. A sample that links images gives the "sample images are not copied" echo.
  - `sample_tab_is_read_only`: open the `article` sample → typing changes nothing, save echoes the read-only message, no file is written anywhere in the TempDir root, and its reader's missing-image list is empty.
- [ ] **Step 2:** Run `cargo nextest run -p en-app --profile task -E 'test(new_from_template) | test(sample_tab)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): sample documents and New from Template`.

### Task 11: full gate, Windows check and the branch review (batch 1 lands)

**Files:**
- Modify:
  - `crates/org-export/tests/it/pdf.rs`: the ignored perf test `pdf_compile_budget` (the small-file latency, 300 KB; `novel_retypeset_time` is the whole-book budget): the IR of `org_fixtures::journal(..)` cut at 300,000 bytes, compiled, page 0 rendered at 1.5 px/pt, in each batch-1 template, release; median of 3 under 1,500 ms per template on this machine (perf budgets are valid only here);
  - `docs/perf.md`: an "Export" section with the Task 2 Step 0 size and link-time numbers, the exe size with the fonts, `pdf_compile_budget` per template, `novel_retypeset_time` (Linux and Windows), the time to the first reader page on `novel(100_000, 1)` and on a 50 KB file, and the typing median with the reader open, on Linux and Windows;
  - `CLAUDE.md`: a "Plan 11 (export) rules" addition for the amendment (templates and API v1; the Typst world serves only what `Assets` and the template hand it; images read only by `export_assets.rs`; user templates read only by `user_templates.rs`; `Expect::Absent` never replaces; the plan 2 amendment line's `org-export/src/theme.rs` becomes `org-export/src/template.rs` and `org-export/typst/`) and the derive exception (`Template`, `Tokens`, `PageSize` and `Mark` hold `f32` and cannot be `Eq`; `pdf::Document` is not `Clone`) and the plan 11 keys line (`C-c C-e` reader; `t`, `f`, `c`, `o`, zoom and paging keys, `RET` and `q` in the reader).

- [ ] **Step 1:** Run `tools/gate.sh --full`. Expected: `gate: passed`.
- [ ] **Step 2:** Build scratch roots outside `~/org` and the Windows org folder: `~/emacsnext-scratch/check/` and `C:\Users\<user>\emacsnext-scratch\check\`. Each holds: an `export.org` with every golden fixture's content joined, plus the planted `SECRET*` words; a CRLF file and a BOM file; `journal.org` from `en-cli gen-fixtures`; `novel.org` from `org_fixtures::novel(100_000, 1)`; a copy of each batch-1 sample with an `images/` folder holding one PNG it links; an existing `export.pdf`.
- [ ] **Step 3:** Run `tools/run-windows.sh --build` (check that every licence file sits next to the exe). Take the timings named under Files and commit `docs: export timings`. If the Windows `novel_retypeset_time` is over 10 s, `board.sh wait` with the numbers instead of going on (the user chose a live whole-book reader).
- [ ] **Step 4:** Ask for the Opus branch review. The brief states the bar first: blocking = breaks behaviour, tests, or the one safety boundary (the export door and `Expect::Absent`: no unconfirmed replace, no `.org` or source write by export, nothing executed or fetched, the Typst world serving only what it is handed); everything else is a ledgered minor. The reviewer goes through the Review Focus above. It gets one fix round, then the same reviewer checks the fix.
- [ ] **Step 5:** File the batched check, without waiting on it: `tools/board.sh issue "Plan 11: check batch 1 templates and the reader on Windows" "<checklist>" plan11-export` then `board.sh wait <#new>`. Checklist:
  - **Reader:** `C-c C-e` (Emacs) and Ctrl+Shift+E (Windows) open it beside the source; the gallery (`t`) shows each template; type in the source: the pages follow a few seconds after you stop, "updating…" shows, typing never stutters; contents panel jumps; close and reopen: same place; double-click jumps to the source; zen hides the chrome; narrow, then reopen: the subtree only.
  - **Templates:** open each batch-1 sample (Help › Sample Documents) and judge the PDF next to its reference: Document, Article, Novel, Standard manuscript, Resume.
  - **New from Template:** make `book.org` from Novel; try again onto `book.org`: refused.
  - **Export:** each format from the reader and from File › Export As, opened in its own app; no `SECRET*` word anywhere; footnotes, images, tables, lists and code look right.
  - **Safety:** pick `export.pdf`: our bar asks, Cancel keeps it; pick `export.org`: refused; the source file is unchanged (`git diff --no-index` against a pristine copy).
  - **Motion off:** no fades.

  The user's notes become follow-up issues. The coordinator merges the branch at this task's commit once `--full` and the review pass; the loop goes on to Task 12 on the same branch.

## Part C — the second batch of templates (lands on its gate)

Templates only: no new writer, no new reader. Each task registers its built-ins in `template.rs` with a commented, made-up sample in `crates/org-export/samples/`, designed against a named reference the report names, and adds fonts only with their licence texts. Every sample's leading keyword block holds `#+EXPORT_TEMPLATE: <its id>`, its images are small made-up files in `crates/org-export/samples/images/` linked as `[[file:images/<name>]]`, and its entries go into `sample_assets` (Task 7a).

### Task 12: org-export — Short story and Report templates

**Files:**
- Create: `crates/org-export/typst/{story,report}.typ`, `crates/org-export/samples/{story,report}.org`
- Modify: `crates/org-export/src/template.rs`, `crates/org-export/tests/it/pdf.rs`

- Short story: the lighter book look on Letter/A4 for sharing a finished story (title, byline, scene breaks, no running heads on page one). Report (Academic's successor): numbered headings (`numbered`, `:UNNUMBERED: t` honoured), contents, captioned figures and tables, footnotes, page numbers.
- [ ] **Step 1: Write the failing tests:** `story_and_report_samples_compile` (sizes, marker phrases); `report_numbers_headings_except_unnumbered`: `* A\n** B\n* C\n:PROPERTIES:\n:UNNUMBERED: t\n:END:` → `page_texts` has `1 A`, `1.1 B` and `C` without a number.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(pdf)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): Short story and Report templates`.

### Task 13: org-export — Resume (modern), Cover letter and Letter templates

**Files:**
- Create: `crates/org-export/typst/{resume-modern,cover-letter,letter}.typ`, `crates/org-export/samples/{resume-modern,cover-letter,letter}.org`
- Modify: `crates/org-export/src/template.rs`, `crates/org-export/tests/it/pdf.rs`

- Resume, modern: the same Org conventions as the classic one, a different design (two-column or accent-led; the builder's call). Letter and Cover letter: sender block (`#+AUTHOR`, `#+ADDRESS`, `#+EMAIL`, `#+PHONE`), `#+DATE`, the recipient block from the `#+TO:` lines in order, the first paragraph starting "Dear" as the salutation, the last paragraph as the closing, `#+AUTHOR` signs.
- [ ] **Step 1: Write the failing tests:** `letters_and_resume_samples_compile`; `letter_blocks_in_order`: two `#+TO:` lines appear on page 0 in order, before the salutation, and the author's name follows the closing.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(pdf)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): Resume (modern), Cover letter and Letter templates`.

### Task 14: org-export — Ebook and Plain manuscript (mono) templates

**Files:**
- Create: `crates/org-export/typst/{ebook,manuscript-mono}.typ`, `crates/org-export/samples/{ebook,manuscript-mono}.org`
- Modify: `crates/org-export/src/{template,epub}.rs`, `crates/org-export/tests/it/{pdf,formats}.rs`

- Ebook: small, screen-sized PDF pages (what the reader shows; the size is the builder's call, about 4.5 × 6.5 in), large comfortable type, chapter openings; its tokens drive the EPUB's CSS (reflowable). Its `default_format` is EPUB. Plain manuscript (mono): plan 11's original Manuscript look (Letter, 1 in margins, IBM Plex Mono 12 pt, double spaced, 2 em indent, ragged), kept for continuity.
- [ ] **Step 1: Write the failing tests:** `ebook_and_mono_samples_compile` (sizes, marker phrases); `ebook_epub_css_follows_tokens`: the EPUB built with `ebook` has a stylesheet naming the template's body font family and line height.
- [ ] **Step 2:** Run `cargo nextest run -p org-export --profile task -E 'test(pdf) | test(formats)'`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(export): Ebook and Plain manuscript templates`.

### Task 15: batch 2 — full gate and the check

- [ ] **Step 1:** Run `tools/gate.sh --full`. Expected: `gate: passed`. Record the exe size with every font in `docs/perf.md`.
- [ ] **Step 2:** Run `tools/run-windows.sh --build`; copy each batch-2 sample into the scratch roots.
- [ ] **Step 3:** File the batched check without waiting on it: `tools/board.sh issue "Plan 11: check batch 2 templates on Windows" "<checklist: open each batch-2 sample (Help › Sample Documents) and judge its PDF next to its reference: Short story, Report, Resume (modern), Cover letter, Letter, Ebook (also its EPUB in a reader), Plain manuscript>" plan11-export` then `board.sh wait <#new>`. No Opus review: the branch is templates only and lands on its gate.

## Notes for later plans

- The rest of `#+OPTIONS:` and per-subtree `EXPORT_*` properties; `{{{title}}}`-style built-in macros (never `eval`).
- A native HTML-faithful preview, if the user wants HTML exactness over PDF exactness.
- Export to Org-compatible LaTeX; export of a whole folder or an agenda view; "export again to the last path".
- Print-shop output (bleed, crop marks, trim presets) stays a non-goal unless the user asks.
- `file:x.org::*H` links drop the search part (Task 3's note; not ruled on in #287, and the golden matches).
- A Typst compile that never ends (a user template's infinite loop) occupies one background thread until the app quits; a cancellable compile is later work.

## Ledgered minors (architect-1)

Not applied in the tasks; each is for the implementer's judgment or later work.

- m6: Typst's transitive data licences (`typst-assets` hyphenation, ICU, syntaxes): ship a generated third-party list (`cargo about`) or note it as later work.
- m7: Linux `link_then_unlink` fallback fails on filesystems without hard links; the echo says "This drive cannot publish a new file safely", not a raw errno.
- m8: Windows sharing violation on replacing an open PDF/DOCX; the echo says "`x.pdf` is open in another app; close it and export again".
- m10: `write_export` hands the canonical target it checked to `write_atomic`/`write_new` rather than canonicalising again.
- m11: `write_new` gives a new file the umask's mode; giving it the source's mode on Unix is a product call at most.
- m12: Hashing a huge existing target reads it whole; a streaming hash or size cap is later work.
- m13: Task 4a sizing: if the brief goes past 30 turns, move `dump.rs` and `tests/golden.rs` into 4b; allow a 4c if 4b's first-diff list is long.

Folded into tasks: m1 (spec, Task 1 Step 5), m2 (Task 1 Step 5), m3 (Task 1 and Global Constraints), m4 and the Task 11 cap rule, m5 (Task 6, Global Constraints), m9 (Task 7a), m14 (Task 8), m15 (Task 10b), m16 (Review Focus 5), m17 (Task 7a: compiles on a 16 MB stack), m18 (Source section).

## Ledgered minors (architect-2)

Not applied in the tasks; each is for the implementer's judgment or later work.

10. **A shadowing user template renamed `user:<id>`** no longer matches its `sample.org`'s keyword. Document this in `templates.md`.
11. **User template files.**
    - Files named `main.typ`, `en.typ` or under `assets/` are shadowed by the generated ones.
    - Hold `Template` in an `Arc`, so up to 50 MiB isn't cloned per compile.
15. **4c is large.** If it passes 30 turns, split it into 4c (footnotes, figures, TOC, scene breaks) and 4d (tags, props, meta, words, `src`, `novel()`).
17. **Part B stalls at Task 8 Step 0** until #270 lands, so Part A (through 7d) runs first. Running batch 2 (12-14) during the wait is a coordinator call; it then falls under Task 11's review.
20. **The four `Expect::Absent` callers** (`saving.rs:131`, `file_bar.rs:113`, `capture_file.rs:266`, `outline_move.rs:737`) need no change beyond edit 9.

Folded into tasks: 1-9, 12-14, 16, 18, 19.
