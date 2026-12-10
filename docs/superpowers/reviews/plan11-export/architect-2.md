# Plan 11 amendment 1: architect ruling (architect-2, 2026-11-26)

**Verdict: APPROVE WITH CHANGES.** Nine required edits, 20 minors. The plan reviewed is at 203577f; the design is `docs/superpowers/specs/2026-11-25-emacsnext-export-templates-design.md`.

**What was checked and needs no change:**
- **Typst API v1 works in 0.15.1.**
  - `dictionary(tpl)` accepts a module (`dict.rs:347`, `ToDict` from `Module`), so `en-hooks(tpl)` can be built as the defaults plus the module's entries whose keys are hook names.
  - The `Introspector` trait has `query(&Selector)`, `query_label` and `position(loc)`, so marks are available.
  - An SVG's `<image href>` resolves through the World, so the World's deny list covers it.
- **Sending `Expect::Absent` through `write_new` only tightens.** It closes the race window and nothing else changes for the four callers.
- **The #287 rulings** are sound. Ruling 5 needs one word on what "plain" means (edit 2).

## Required edits

1. **The loop can't run the amendment yet.** Append to the "Amendment 1" paragraph: "**Before Task 4b runs:**
   1. Merge `main` into `loop/plan11-export`.
   2. Remove `waiting-on-you` from #287.
   3. Retitle #288-#296 to the amended headings and update their bodies' section names.
   4. Create the new issues in exactly this order, so ties on the task integer sort by issue number: 4c, 5b, 6b, 7b, 7c, 7d, 10d, 10e, 10f, 10g, 10h, 12, 13, 14, 15."
2. **Task 4b.**
   - **Files** become: `crates/org-export/src/{from_org,inline,dump}.rs`, `crates/org-export/tests/it/{golden,ir}.rs`, `crates/org-export/tests/golden/{footnotes,noexport_and_comment}.org` (+ regenerated `.dump`s), `tools/org-golden-export.el`.
   - **Add to the rulings paragraph:** "Task 2's and Task 3's IR tests are updated to these rulings: `subtree_scope_promotes` expects `Heading(1)`, and a test that expected the stem as a missing title expects `""`. 'Plain text' for a subtree title means the title's inline nodes with marks removed (`plain`), so `The *root* heading` gives `The root heading`."
   - **Replace Step 1's last two sentences and Step 3's footnote sentence with:** "Footnote definitions leave the flow in 4b, so `noexport_and_comment` (with `SECRETFOOTNOTE`) passes. The `footnotes` case stays `#[ignore = "task 4c"]`; 4c builds `Footnote` and removes that ignore. No temporary footnote form is written."
   - **Replace the `KNOWN_DIFFS` paragraph with:**

     > `KNOWN_DIFFS: &[(&str /* case */, &str /* Org's line */, &str /* our line, "" = absent */, &str /* reason */)]`. Before comparing, the test replaces each listed Org line with ours (or removes it). The rest of the case must then match exactly, and a listed line that does not occur fails. The entries are:
     > - `macros`: the expanded line becomes the literal `{{{…}}}` line;
     > - `options`: `H1 TODO A task` becomes `H1 A task`;
     > - `select_tags`: the line `P PARENT-BODY …` is absent (privacy);
     > - `subtree.subtree`: `TITLE The [b:root] heading` becomes `TITLE The root heading`;
     > - `deep`, only if Org's levels differ.

     (The current whole-case check would hide rulings 1 and 3.)
3. **Task 4c: unique anchors, and `meta` never from excluded text.**
   - **Add under Produces:**
     - "**Anchors are unique:**
       - among exported headings in file order, the first keeps its `CUSTOM_ID`/`ID`;
       - a later duplicate, or a value equal to a generated `h-<n>`, gets `h-<index>`, and links by that value resolve to the first, as Org's do;
       - empty values are ignored."
     - "**`Export.meta`, `template` and `toc`** are read from the preamble (always) and from kept sections. A keyword line inside an excluded or COMMENT subtree never reaches them."
   - **Add to `headings_keep_tags_props_and_src`:** "Two headings with `:ID: same` get distinct anchors, and `[[id:same]]` links to the first. A `#+TO: SECRETTO` inside a `:noexport:` subtree is not in `meta`."
   - (A Typst `link(label(..))` to a duplicate label fails the whole compile.)
4. **Split the four tasks that won't finish in about 30 turns.**
   - **Task 5 becomes 5 and 5b.**
     - **5, "the template registry and HTML":** `template.rs`, `html.rs` and the `lib.rs` items. Tests: `html_escapes_and_renders_tables`, `templates_change_css_not_text_and_user_api_checked`, `suggested_name_is_safe`, and `footnotes_render_as_notes` limited to HTML.
     - **New 5b, "Markdown":** `markdown.rs` and `build(.., Markdown, ..)`. Tests: `markdown_round_trips_through_commonmark` and `markdown_footnotes` (`[^1]` and `[^1]: `). Commit `feat(export): Markdown from the IR`.
   - **Task 6 becomes 6 and 6b.**
     - **6:** `zip.rs`, plus DOCX and EPUB without footnotes or images (tokens, tables, headings above 6, verse, links, captions as `Caption` paragraphs, chapters, nav, identifier, language, raw HTML dropped in XHTML). Tests: `docx_and_epub_parts_are_well_formed` (no footnotes clause), `exports_are_deterministic`, `private_text_absent_from_every_format`, `epub_chapters_at_level_one`.
     - **New 6b, "notes and images in DOCX and EPUB":**
       - Word footnotes: `word/footnotes.xml`, its relationship and content-type entries, and `w:footnoteReference`.
       - EPUB endnotes: `notes.xhtml`, with back links.
       - Embedded images: `word/media/`, with a `w:drawing` sized from the raster's pixel size (`typst::visualize::RasterImage`); an SVG uses `width` from `props`, else the text width. In EPUB, `OEBPS/images/`, listed in the OPF.
       - Tests: `images_embed_only_from_assets`, and `docx_and_epub_notes` (`word/footnotes.xml` holds the definition's text and there is a `w:footnoteReference`; `notes.xhtml` has a back link).
       - Commit `feat(export): footnotes and images in DOCX and EPUB`.
   - **Task 7a becomes 7a and 7b; the old 7b and 7c become 7c and 7d.**
     - **7a, "the world, API v1 and the engine":**
       - `pdf/{mod,markup,preview}.rs`, `en.typ`, and a minimal working `document.typ` (no design pass);
       - `Document` with `marks`, `catch_unwind`, the 16 MB stack and `build(Pdf)`;
       - fonts and licences for that minimal look; PDF joins `private_text_absent_from_every_format`.
       - Tests: `typst_syntax_in_prose_is_literal`, `world_serves_only_its_files`, `preview_document_is_the_pdf`, and `marks_rise_and_headings_land_on_their_page` (two headings with a `pagebreak` between them: the `marks()` offsets rise, and the second heading's mark is on page 1).
     - **New 7b, "the Document and Article templates":** `document.typ` designed to the quality bar, `samples/document.org`, and the old 7b's Article part. Tests: `document_sample_compiles_with_its_page_size`, `article_sample_compiles` (sizes and marker phrases), and `novel_retypeset_time` in `document`, with the stop-and-report rule.
     - **7c, "the Novel template":** the old 7b's Novel part. Tests: `novel_sample_compiles` (432 × 648 pt and marker phrases) and `novel_chapters_start_pages_and_scene_breaks_show`. Rerun `novel_retypeset_time` with `novel`.
     - **7d:** the old 7c (Standard manuscript and Resume classic), unchanged.
   - **Task 10g becomes 10g and 10h.**
     - **10g, "org-store: `Expect::Absent` never replaces":** the `lib.rs` change, the `gate.sh` widening and `absent_save_never_replaces`. Also run the existing capture, keep-mine and move tests (`cargo nextest run -p org-store -p en-app --profile task`). Commit `feat(store): Absent saves never replace`.
     - **New 10h, "sample documents and New from Template":** the rest of the old 10g. Tests: `new_from_template_creates_once`, `sample_tab_is_read_only`.
   - **Update the references:**
     - Review Focus 1: 10g becomes 10g/10h.
     - Review Focus 4: `novel_retypeset_time` moves to 7b.
     - Shared interfaces: "Tasks 5-7c" becomes "Tasks 5-7d".
5. **Resumes and manuscripts in HTML, DOCX, Markdown and EPUB.** Today a DOCX or HTML resume would silently drop every employer and every date.
   - **Add to Task 5's Produces:** "`template::materialise(e: &Export, kind: DocKind) -> Export` (crate-private). `build` applies it to every format except PDF, which reads props and `meta` through the hooks.
     - Resume: a `Para` with the contact line at the top (`EMAIL`, `PHONE`, `ADDRESS`, `WEBSITE`, `LINKEDIN`, joined by ` · `), and after each level-2 entry heading a `Para` of `ORG · LOCATION · DATES` (those present).
     - Manuscript: the contact block lines and `about N words` at the top.
     - Other kinds: unchanged.

     Markdown uses `t.kind` for this only."
   - **Add to `templates_change_css_not_text_and_user_api_checked`:** "A resume-shaped inline document (`** Engineer` with `:ORG: Acme` and `:DATES: 2020-2024`), rendered as `resume-classic` HTML, contains `Acme` and `2020-2024` and no `:ORG:`."
   - **Add to 6's `docx_and_epub_parts_are_well_formed`:** "The same document's DOCX `word/document.xml` contains `Acme`."
6. **Sample documents: the pinned template and bundled images.**
   - **Add to 7a's Produces and to the Part C preamble:** "Every built-in sample's leading keyword block holds `#+EXPORT_TEMPLATE: <its id>`. A sample's images are small, made-up files in `crates/org-export/samples/images/` (`include_bytes!`), linked as `[[file:images/<name>]]`. `pub fn sample_assets(template_id: &str) -> Assets` returns them."
   - **Add to 7b's `document_sample_compiles_with_its_page_size`:** "For every `builtins()` entry with a sample, `org_to_ir(sample).template == Some(id)`. The article sample compiled with `sample_assets("article")` reports no missing image."
   - **Add to 10h:** "The Sample tab's reader uses `sample_assets(id)` instead of `collect_assets`. New from Template writes only the `.org` file (no new writer), and its echo adds 'sample images are not copied' when the sample links any. Its reader then lists them as not found."
   - **Add `sample_assets` to Shared interfaces.**
7. **`export_assets.rs` sniffs the bytes, not only the name.** A renamed text file, or a symlink to a private file, would otherwise ship inside the DOCX or EPUB.
   - **In Task 9's Produces, after "(ASCII case-insensitive)", add:** "and its first bytes match that format (PNG `89 50 4E 47 0D 0A 1A 0A`; JPEG `FF D8 FF`; GIF `GIF87a`/`GIF89a`; SVG: valid UTF-8 with `<svg` in the first 1 KiB). Otherwise it is not loaded ('not an image')."
   - **Replace the `assets_load_only_images_under_the_caps` bullet with:** "Links to `pic.png` (a real PNG), `fake.png` (a text file holding `SECRETIMAGE`), `secret.txt`, `big.png` (21 MiB, `// gate: allowed`) and `missing.png`. `Assets` holds only `pic.png`; the other four are in the not-loaded list with their reasons."
8. **User templates: never the default, syntax checked at load, contained by the canonical folder.**
   - **In Task 8, replace the `choose_template` sentence with:** "`choose_template(e, remembered, all)`: `all` is the built-ins first, then the loaded user templates. The order is `e.template` if it names one of `all`, else `remembered` if it does, else the first **built-in** of `guess_kind(e)`, else `document`. A user template is used only when named or picked."
   - **Add to Task 5's `user_template` sentence:** "It also parses `template.typ` with `typst::syntax::parse` and refuses a source with syntax errors (the first error's message)."
   - **Add to 10f's Produces:** "Containment is decided against the canonical `<data_dir>/templates`:
     - a `<id>` entry that is itself a symlink is skipped with the error 'linked template folders are not read';
     - a file is read only if its canonical path is under the canonical `<data_dir>/templates/<id>`."
   - **Add to `bad_user_templates_never_default`:** "(Unix) `templates/y`, a symlink to a folder holding a valid template, is not loaded."
9. **`Expect::Absent` over a dangling symlink.** Here `verify` gives `Same`, but `rename_noreplace` gives `AlreadyExists`, so Keep mine would loop.
   - **Add to 10g's org-store bullet:** "On `AlreadyExists`, `save` re-runs `verify`:
     - `Changed(l)` becomes `Conflict(Changed(l))`;
     - `Same` (a dangling symlink, or an entry the read cannot see) becomes `SaveError::Io("<name> is a link to a missing file; nothing was written")`, never `Conflict(Same)`."
   - **Add to `absent_save_never_replaces`:** "(Unix) A dangling symlink at the path gives that `Io` error, and the link is unchanged."

## Ledgered minors

1. **Mark placement.**
   - A heading's mark comes from the heading's own location (its label), not from a preceding `metadata`. A chapter's `pagebreak` would leave a preceding mark on the previous page.
   - A block's `metadata` goes inside the block's content, at its start, never between paragraphs, where it could disturb first-line indents.
2. **Gallery thumbnails** compile a capped prefix: up to the second level-1 heading, or about 20 KB. Without the cap, a novel's gallery runs N whole-book compiles.
3. **Scene breaks.**
   - `#` alone is an Org comment line, so drop it from 4c's scene-break forms.
   - A column-0 `***` may scan as a heading, so samples use the indented `* * *` or `-----`.
4. **`en.typ`'s header** says that a `section` override keeps a `heading` with `label(info.anchor)`. Otherwise anchor links fail to compile.
5. **`info.numbered`** is false when `UNNUMBERED` is `t` or the tags hold `frontmatter`/`backmatter`.
6. **10a's `novel(150_000, 1)`** must stay under `PREVIEW_MAX_BYTES`. Assert its length first, and keep the generator's words short.
7. **Task 11 budgets.** `pdf_compile_budget` (300 KB) is the small-file latency; `novel_retypeset_time` is the whole-book budget. Say so in Task 11.
8. **"Reader beside"** means the next tab in the same pane until plan 10 Task 4a lands.
9. **Pin template.**
   - In a narrowed view, plan 6 drops splices outside the range, so echo "Widen to pin the template" instead.
   - It is refused in a Sample tab.
10. **A shadowing user template renamed `user:<id>`** no longer matches its `sample.org`'s keyword. Document this in `templates.md`.
11. **User template files.**
    - Files named `main.typ`, `en.typ` or under `assets/` are shadowed by the generated ones.
    - Hold `Template` in an `Arc`, so up to 50 MiB isn't cloned per compile.
12. **`template.toml` has no `formats`.** State the default.
13. **Empty title.** The PDF metadata title, the HTML `<title>` and the EPUB `dc:title` are the stem.
14. **Derives.** `Template`, `Tokens`, `PageSize` and `Mark` can't be `Eq` (`f32`), and `pdf::Document` isn't `Clone`. Record the exception in CLAUDE.md's plan 11 section.
15. **4c is large.** If it passes 30 turns, split it into 4c (footnotes, figures, TOC, scene breaks) and 4d (tags, props, meta, words, `src`, `novel()`).
16. **#287's Task 3 note** (`file:x.org::*H` drops the search part) was not ruled on, and the golden matches. Add it to "Notes for later plans".
17. **Part B stalls at Task 8 Step 0** until #270 lands, so Part A (through 7d) runs first. Running batch 2 (12-14) during the wait is a coordinator call; it then falls under Task 11's review.
18. **New from Template** refuses names the index ignores (a leading `.`, `#…#`, a trailing `~`).
19. **Help › Sample Documents** lists `builtins()` plus the loaded user templates that have a `sample.org`.
20. **The four `Expect::Absent` callers** (`saving.rs:131`, `file_bar.rs:113`, `capture_file.rs:266`, `outline_move.rs:737`) need no change beyond edit 9.
