# Export: writing for the templates

A document says what it is with ordinary Org. Nothing here needs Emacs. The easiest start is a
sample:

- **Help › Sample Documents** opens a template's sample, read-only, with the reader beside it.
- **File › New from Template…** writes that sample to a new `.org` file in your Org folder and opens
  it with the reader beside it. It never replaces a file and creates no folder. Only the `.org` file
  is written: sample images are not copied, so the reader lists them as not found until you add your
  own.

Built-in templates: Document, Article, Novel, Standard manuscript and Resume, classic. Your own
templates are described in [templates.md](templates.md); one with a `sample.org` is offered by both
commands.

## Every kind

- `#+TITLE`, `#+SUBTITLE`, `#+AUTHOR`, `#+DATE`, `#+EMAIL` for the title block (each template shows
  what suits it).
- `#+LANGUAGE` (such as `en` or `pt-BR`) sets hyphenation and quotes.
- Headings tagged `:noexport:` are left out, with everything under them.
- The property `:UNNUMBERED: t` keeps a heading out of numbering.
- A line that is only `* * *` (indented), an indented `***`, or Org's horizontal rule `-----` is a
  scene break. A `***` at the start of a line is a heading.
- `#+CAPTION:` above a table or an image captions it.
- `#+TOC: headlines 2` places a table of contents there.

## Novel and manuscript

- Level-1 headings are chapters.
- A `#+begin_quote` block that comes first under a level-1 heading is set as an epigraph.
- In the Novel template, a level-1 heading tagged `:part:` is a part page, and its level-2 headings
  are the chapters.
- Headings tagged `:frontmatter:` (dedication, epigraph, foreword) or `:backmatter:`
  (acknowledgements, about the author) are unnumbered; put them before and after the chapters. In the
  Novel template a front-matter heading also tagged `:copyright:`, `:dedication:` or `:epigraph:` is
  set as that page, without its title.
- The Manuscript template reads `#+ADDRESS`, `#+PHONE` and `#+EMAIL` for the contact block and counts
  the words itself.

## Article and document

Headings are sections.

## Resume

- `#+TITLE` is your name.
- `#+EMAIL`, `#+PHONE`, `#+ADDRESS`, `#+WEBSITE` and `#+LINKEDIN` make the contact line.
- Level-1 headings are sections (Experience, Education, Skills).
- A level-2 heading is an entry: its title is the role or degree, the properties `:ORG:`,
  `:LOCATION:` and `:DATES:` fill the entry line, and its body is the detail.
- A section whose body is only a plain list is set as a skills list.

## Which template a document uses

1. `#+EXPORT_TEMPLATE: <id>` in the file, when it names a template.
2. Else the template last picked for that file in the reader (remembered in the app's data; the file
   is not touched). New from Template remembers a user template you picked; a built-in sample names
   itself in `#+EXPORT_TEMPLATE`.
3. Else a guess from the document's shape, among the built-ins:
   - a `#+TO:` line: a letter;
   - two or more level-2 headings with `:ORG:` or `:DATES:`: a resume;
   - three or more level-1 headings and at least 20,000 words: a novel;
   - anything else: a document.
4. Else, when there is no built-in of that kind (there is none for letters yet), Document.

A user template is never chosen by guessing: pick it, or name it in the file.

**Pin template in file** (`M-x export-pin-template`) writes the `#+EXPORT_TEMPLATE:` line through
the buffer, as one undo step, so the choice travels with the file. Picking a template in the reader
alone never edits the file.
