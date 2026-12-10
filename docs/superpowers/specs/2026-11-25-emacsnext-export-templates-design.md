# Export templates and the reader — design

Date: 2026-11-25. Status: draft for the user's approval (builder check done; answers folded in). Amends plan 11
(`docs/superpowers/plans/2026-11-22-emacsnext-plan11-export.md`) and replaces #148 (reading view looks).

## Intent and why

The user writes documents in Org (articles, documents, resumes, long-form novels) and wants to export them
as super nice PDFs, always digital (screen, email, upload), from a library of excellent templates. Before
exporting they want to see the finished document, in its template, comfortable enough to read the whole thing
through: that is "the reader". Writing stays in the normal editor; the reader is a separate view you look at,
never type in (user, 2026-11-25).

What the user said, in order: "an excellent reader with preview like Typora, many excellent templates, export
like PDF with preview"; "export is for documents I write, articles etc"; "a separate reader"; "a long form
article or book"; "it is for writing documents in Org and exporting super nice PDFs and templates"; "always
digital but standard types for writers, resumes, docs and long form novels". Approach: the user took the
recommendation ("your pick").

## Goals

1. A template library covering the standard types a writer needs, each one excellent on its own:
   novel, standard manuscript, short story, article/essay, report, general document, resume (two styles),
   cover letter, letter, ebook. About a dozen built in.
2. Each document picks its template; the preview and every export use it.
3. The reader: a full-window view of the real typeset pages in the chosen template, with a contents panel,
   zoom, and the place you stopped remembered per file. It updates as you type in the editor.
4. Your own templates: a Typst template dropped into the app data folder appears in the picker.
5. The document features these types need, which plan 11 left out: real footnotes, a table of contents,
   images in the PDF, title pages, running headers and page numbers, chapter openings, scene breaks.

## Non-goals

- Typing in the reader (a WYSIWYG editor like Typora). The editor keeps its plan 8 marker concealment.
- Print-shop output (bleed, crop marks, CMYK, KDP/IngramSpark trim presets). Output is digital.
- A visual template editor. Templates are tuned in code (built-ins) or in a `.typ` file (user templates).
- Reading Org notes in the reader: TODO keywords, tags, drawers and planning lines are not rendered as chips.
  The #148 Shine/Tufte note-reading looks are dropped; #148 closes as superseded.
- LaTeX, pandoc, or any tool the user must install.

## Anti-goals (a failure even if everything else works)

- Export or preview changes a byte of the source `.org` file, or writes any `.org` file. (Plan 11's door.)
- The preview makes typing lag, or the reader stutters while the editor is used.
- An export needs the network, an installed program, or a font the user has to find.
- A template looks merely acceptable. Each built-in must hold up next to a professionally designed
  document of its type (the builder compares against references, below).
- The PDF and the reader disagree: the reader shows the pages the PDF will have.

## Constraints

- Everything in plan 11's Global Constraints stands (one export door `org_store::write_export`, no `.org`
  targets, build off the UI thread, preview cap, generations, the IR as the hub, Emacs goldens for what Org
  keeps or drops).
- Typst `=0.15.1` in memory, as ezwrite. Fonts are bundled (OFL or similar, licence texts shipped), never read
  from the system, so output is identical on every machine.
- One change to plan 11's sandbox: the Typst world may read the image files a document links to, read-only,
  resolved like Org's `file:` links (relative to the source file), PNG/JPEG/SVG/GIF only, no other files and
  no network. A missing or unreadable image renders its alt text and the preview says which.
- Windows is the platform that must work.

## Approaches

- **A. Our own Typst templates, built in (picked, with C).** Each template is a Typst design plus a token
  set. PDF and the reader are exact; HTML, EPUB and DOCX take the same tokens (fonts, sizes, spacing,
  colours) as plan 11 already does. Consistent and fully ours; costs design work per template.
- **B. Bundled Typst Universe templates.** Polished community designs, MIT licensed, each needing an adapter
  from our IR and a pin to Typst 0.15.1. Used **only for resumes**, where good designs exist and structure
  (jobs, dates, skills) is the hard part. Elsewhere, B is a source of reference, not of code.
- **C. User templates.** A folder in app data with a Typst file and a small manifest. Cheap once A exists.
- **Rejected:** LaTeX/pandoc (an install, slow, not in-process); a native GPUI renderer for the reader
  (plan 11's architect already rejected it: it drifts from every output and never matches the PDF);
  HTML/CSS paged rendering (GPUI cannot embed a browser).

## The design

### Templates

- A template has an id, a label, a **kind** (novel, manuscript, story, article, report, document, resume,
  letter, ebook), default page size, the formats it supports, and a Typst preamble that defines how each IR
  node is set. Plan 11's `Theme` enum becomes this registry; Manuscript, Academic and Blog become three of
  its entries (Academic as the report/paper look, Blog as the article look).
- **Built-in set** (the builder designs each against references and may rename):
  1. **Novel**: book interior on 6 × 9 in pages: serif text, justified, first-line indents, chapter openings
     (sink, number in words or figures, optional drop cap or small caps lead-in), scene-break ornament,
     running heads (author / title), front matter (title page, copyright, dedication, contents).
  2. **Standard manuscript**: the submission format agents and editors expect (Shunn-style): Letter, 1 in
     margins, 12 pt Courier-like or Times-like, double spaced, contact block, approximate word count, title
     halfway down page one, header `Surname / Title / page`, `#` scene breaks, "END" at the close.
  3. **Short story**: lighter book look on Letter/A4 for sharing a finished story.
  4. **Article / essay**: single column, generous measure, title, subtitle, byline, date, pull quotes,
     footnotes. (Blog's successor.)
  5. **Report / paper**: numbered headings, contents, figures and tables with captions, footnotes, page
     numbers. (Academic's successor.)
  6. **Document**: plain, clean general-purpose document.
  7. **Resume, classic** and 8. **Resume, modern**: from approach B (adapted MIT templates) or designed here
     if none fits Typst 0.15.1.
  9. **Cover letter** and 10. **Letter**: sender block, date, recipient, salutation, closing, signature line.
  11. **Ebook**: the look for novels and long articles read on a tablet or phone. Its PDF is small,
     screen-sized pages (what the reader shows), and its tokens drive the EPUB's CSS (reflowable). (Claude's
     call.)
  12. **Plain manuscript (mono)**: plan 11's current Manuscript, kept for continuity.
- **User templates:** `<app data>/templates/<id>/template.typ` plus `template.toml` (label, kind, page size,
  `api = 1`). They are written for this app, against one documented, versioned interface (the document's data,
  its keywords, and how each IR node is set); a later interface change bumps `api` and keeps version 1 working.
  Typst Universe packages (`@preview/...`) are not resolved; an existing community template needs adapting
  (Claude's call).
  The Typst world for a user template can read only its own folder (plus the document's images). A template
  that fails to compile shows its error in the reader and is never the default.

### Sample documents (user, 2026-11-25: "include some Org files that output beautiful templates")

- Every built-in template ships with a **sample Org document** written for it, made up (never corpus content),
  that shows off everything the template does, so opening it in the reader gives a beautiful result at once:
  - Novel: title page, copyright, dedication, epigraph, a part, three short chapters, scene breaks, a footnote;
  - Standard manuscript: a short story with the contact block and scene breaks;
  - Article: title, subtitle, byline, pull quote, footnotes, an image with a caption;
  - Report: numbered sections, contents, a table and a figure with captions, footnotes;
  - Resume (each style): a full made-up person with experience, education and skills;
  - Letter and cover letter: a complete letter each; and the rest likewise.
- The samples double as the documentation of the Org conventions (each is commented with `#` lines saying which
  keyword, tag or property does what) and as the test fixtures and the user's check PDFs (Quality bar).
- **Help › Sample documents** opens a sample read-only from the app's bundled copy (it is not a user file).
- **File › New from template…** asks for the template and a new file name in a folder the user picks inside the
  root, and creates the file from the sample through `org_store::save` with `Expect::Absent` (the existing
  door; no new writer). It never replaces an existing file, and the guard (`EMACSNEXT_WRITE_GUARD`) applies.
  The new file opens in the editor with the reader beside it, pinned to that template
  (`#+EXPORT_TEMPLATE:` is part of the sample).
- User templates may ship their own `sample.org` next to `template.typ`; it shows in the same two places.

### Which template a document uses

1. `#+EXPORT_TEMPLATE: <id>` in the file, if present (our own keyword; Org ignores unknown keywords).
2. Else the template last picked for that file in the reader, remembered in app data (no file write).
3. Else a guess from the document's shape (a `#+KIND:`-free heuristic is the builder's call; e.g. a
   resume heading structure) and otherwise **Document**.

Picking a template in the reader never edits the file. A command "Pin template in file" inserts the
`#+EXPORT_TEMPLATE:` line through the buffer (a normal, undoable splice) for users who want it travelling with
the file.

### Org conventions per kind (how a document says what it is)

Read from the file; nothing here needs Emacs. The builder writes these up as a short user doc.

- **Common:** `#+TITLE`, `#+SUBTITLE`, `#+AUTHOR`, `#+DATE`, `#+EMAIL`, `#+LANGUAGE` (hyphenation and quotes).
  Headings with `:noexport:` are dropped (plan 11). `:UNNUMBERED: t` keeps a heading out of numbering.
- **Novel / story / manuscript:** level-1 headings are chapters (a level-1 heading tagged `:part:` is a part
  page and its children are chapters). Headings tagged `:frontmatter:` (dedication, epigraph, foreword) come
  before chapter one, unnumbered; `:backmatter:` (acknowledgements, about the author) come after. A line of
  only `* * *`, `***` (not a heading: indented or as a paragraph) or Org's horizontal rule `-----` is a scene
  break. `#+begin_quote` under a chapter heading's first lines is an epigraph. Manuscript reads
  `#+ADDRESS`, `#+PHONE` for the contact block and computes the word count itself.
- **Article / report / document:** headings are sections; report numbers them. Captions come from
  `#+CAPTION:` above a table or image. `#+TOC: headlines 2` or the template's own default places a contents.
- **Resume:** `#+TITLE` is the name; `#+EMAIL`, `#+PHONE`, `#+ADDRESS`, `#+WEBSITE`, `#+LINKEDIN` (and similar)
  form the contact line. Level-1 headings are sections (Experience, Education, Skills, …). Under a section,
  a level-2 heading is an entry: its title is the role or degree, properties `:ORG:`, `:LOCATION:`, and
  `:DATES:` (free text, or an Org date range) fill the entry line, its body or list is the detail. A section
  whose body is a plain list renders as a skills list.
- **Letter / cover letter:** `#+TO:` (multi-line via repeated keywords) is the recipient block, `#+DATE`,
  the first paragraph starting "Dear" is the salutation, the last paragraph is the closing, `#+AUTHOR` signs.

### Document features added to plan 11

- **Footnotes:** `[fn:1]` references and `[fn:1] text` definitions (and inline `[fn:: text]`) become real
  footnotes in PDF (Typst `footnote`), endnotes in EPUB, footnotes in DOCX, linked notes in HTML/Markdown.
  Replaces plan 11's "footnotes keep their text" and its `KNOWN_DIFFS` entry.
- **Table of contents:** per template default, overridable with `#+TOC:` and `#+OPTIONS: toc:` (just `toc`,
  not the rest of `#+OPTIONS`).
- **Images** in PDF, DOCX and EPUB (embedded), with `#+CAPTION` and `#+ATTR_ORG: :width` honoured where
  meaningful. Replaces plan 11's alt-text-only rule.
- **Typography:** smart quotes and dashes per `#+LANGUAGE`, hyphenation, widow/orphan control, small caps
  where a template asks. (Typst provides most; the IR must not pre-escape them away.)
- **Title page and metadata:** from the keywords above; PDF metadata (title, author, language) set.

### The reader

The plan 11 preview tab, grown into the reader:

```
┌──────────────────────────────────────────────────────────────────────┐
│ ☰ Contents │ Novel ▾ (gallery)  │ PDF ▾  │  −  100%  +  │  Export…   │
├────────────┼─────────────────────────────────────────────────────────┤
│ Title page │            ┌──────────────────────────┐                 │
│ Chapter 1  │            │        CHAPTER ONE       │                 │
│ ▸ Chapter 2│            │   The text, in the real  │                 │
│ Chapter 3  │            │   pages of the PDF...    │                 │
│            │            └──────────────────────────┘                 │
│            │            ┌──────────────────────────┐                 │
│            │            │  page 2                  │      p. 2 / 214 │
└────────────┴─────────────────────────────────────────────────────────┘
```

- Pages scroll continuously, centred, on a neutral backdrop (dark in dark themes). Zoom: fit width, fit
  page, and steps; keyboard paging (Space/Shift+Space, PgUp/PgDn, Home/End).
- **Contents panel:** the document's headings; click jumps to the page; the current section is marked.
- **Template gallery:** opening the picker shows the first page of the document in each template of the
  document's kind (and "All templates"), rendered small; picking one re-typesets. Plan 11's three fixed
  columns side by side are replaced by this.
- **Full window:** a toggle hides the sidebar and tab bar (zen for the reader).
- **Remembered place:** last page and zoom per file and template, in app data.
- **Live, whole book (user, 2026-11-25: "1b"):** the reader always shows the whole scope, even a
  novel-length file, and re-typesets a few seconds after typing stops, with a small "updating…" mark while a
  compile runs. Never a capped book, never chapter-at-a-time compiles (they would break page numbers, running
  heads and chapter numbers). The compile stays off the UI thread, so typing never waits on it. The reader
  keeps your place by heading anchor, not page number, so a long edit above doesn't jump you.
- **Jump back:** double-click (or a key) on a page opens the editor at that text (the IR keeps source
  offsets; the builder's call how precise).
- Plan 11's `PREVIEW_MAX_BYTES` (300,000) rises so a 150k-word novel (≈1 MB) previews whole; the cap bar stays
  only past that, as a guard. The measure is compile latency, not the typing budget: the builder measures a
  re-typeset of a 100k-word novel fixture on Windows and reports it (target: a few seconds; if it is far worse,
  stop and report rather than cap).
- **Narrowing (user, 2026-11-25: "2b"):** plan 11's rule stands. A narrowed editor's reader and its export show
  only that subtree, as its own document, with the heading as its title.

### Export

Plan 11's flow (pick a file, confirm replace, one door) is unchanged. The export dialog defaults to the
template's natural format (PDF for most, EPUB offered with Novel/Ebook, DOCX offered with Manuscript and
Resume). PDF is the priority: every built-in template must produce an excellent PDF; HTML, DOCX and EPUB carry
the template's tokens and must be clean and correct, not pixel-matched.

## Quality bar for templates

Each built-in is designed against named references the builder collects (for example: a well-set trade
paperback interior for Novel, the Shunn manuscript guide for Standard manuscript, well-regarded Typst/LaTeX
resume designs for Resume, a good magazine long-read for Article). The builder renders a sample document per
template: the template's sample document (above) is that fixture.

The user's look at the sample PDFs is a batched check issue, not a merge gate (standing rule: loops never wait
for checks); their notes become follow-up issues (Claude's call).

**Two batches (Claude's call):** the first landing carries plan 11's core plus Document, Article, Novel,
Standard manuscript and one Resume; Short story, Report, the second Resume, Cover letter, Letter, Ebook and the
mono manuscript follow in a second branch. The high-risk Opus review covers the first branch (the door and the
widened image sandbox); the second is templates only and lands on its gate.

## Order

- Plan 11, amended by this design, is next after plan 10 Task 2b (#270). Plan 11's Part A (the door, IR,
  goldens, renderers) needs nothing from plan 10 and can start at once; its Part B (the reader tab) uses plan
  10's `Buffer`, which exists after Task 2b.
- Plan 10's remaining tasks resume after plan 11 or alongside it, as the user prefers.
- #148 closes as superseded by this design.

## Left to the builder

- Template ids, names and exact typography (within the quality bar); fonts (OFL, bundled, licence texts
  shipped); how many fonts the bundle can afford in exe size (report the size).
- The shape heuristic for a default template; how precise "jump back to the editor" is.
- Whether resumes use an adapted Typst Universe template (MIT, notice shipped) or an own design.
- How the amendment is split into tasks; plan 11's existing tasks are edited, not duplicated.
- Whether `PREVIEW_MAX_BYTES` can rise, from measurement.
