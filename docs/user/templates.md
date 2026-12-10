# User templates

You can add your own export templates. They are read from `templates/` in the app data folder
(`~/.local/share/orgsidian/` on Linux, `%LOCALAPPDATA%\orgsidian\` on Windows, or the folder given
with `--data-dir`). The app only reads
there; it creates nothing.

## Folder layout

```
templates/
  plain/              the template's id
    template.toml     required: the manifest
    template.typ      required: the Typst source
    sample.org        optional: an Org sample
    parts/mark.typ    any other files, read by relative path
    fonts-note.txt
```

- A folder that is a link is not read ("linked template folders are not read"). Inside a template,
  a link that leads out of its folder is not read, and linked sub-folders are not entered.
- One template may hold at most 50 MiB.
- Folders whose name starts with `.` are ignored.
- A folder named like a built-in template (say `document`) gets the id `user:document`; it never
  replaces the built-in.
- Files named `main.typ`, `en.typ`, or under `assets/` are shadowed by the ones the app generates.
- The folder is read again each time a reader or its template gallery opens.

In the gallery a user template is listed under its kind, marked "yours". One that cannot be loaded,
or does not compile, shows its error on its card. A user template is never chosen by default: pick
it in the gallery, or name it in the file with `#+EXPORT_TEMPLATE: <id>`.

A `sample.org` that names its own folder in `#+EXPORT_TEMPLATE` stops matching when the folder
shadows a built-in: the id is then `user:<id>`, so write that in the keyword.

## template.toml

```toml
api = 1
label = "Plain"
kind = "document"
page = "a4"
formats = ["pdf", "html"]
```

| key | value |
|---|---|
| `api` | required, `1` |
| `label` | required, the name shown |
| `kind` | required: `novel`, `manuscript`, `story`, `article`, `report`, `document`, `resume`, `letter` or `ebook` |
| `page` | required: `letter`, `a4`, `6x9` (inches) or `<width>x<height>pt`, each side at most 14400 |
| `formats` | optional list of `md`, `html`, `pdf`, `docx`, `epub` |

When `formats` is left out the template offers all five. The format first offered is PDF when it is
listed, else the first one listed.

`template.typ` lays out the PDF and the preview. The other formats take their look from the built-in
template of the same kind (the plain look if there is none).

## API v1

This is the header of `crates/org-export/typst/en.typ`, which defines the interface:

```typst
// orgsidian Typst API v1: what every template, built-in or user, is written against.
//
// A template is `template.typ`. It must define
//
//   #let template(doc, body) = { .. }
//
// which sets the pages, the fonts and the title block and then places `body`. A template's
// other files are read and imported by their relative paths (`#import "parts/a.typ": *`).
// Nothing else can be read: no other file, no package (`@preview/..`), no date.
//
// `doc` is a dictionary:
//
//   title     string, may be empty
//   stem      string, the file's name without extension
//   author    string, may be empty
//   language  string, a BCP-47 tag such as "en" or "pt-BR" (text `lang` and `region` are set)
//   words     integer
//   toc       "default" (the template decides), "off", or a depth (integer)
//   meta      dictionary: keyword name (upper case) -> array of its values, in order
//   kind      string: "novel", "manuscript", "story", "article", "report", "document",
//             "resume", "letter" or "ebook"
//
// `body` calls only standard Typst elements (`heading` through the `section` hook, paragraphs,
// `list`, `enum`, `terms`, `table`, `figure`, `image`, `footnote`, `quote`, `raw`, `link`,
// `outline` through the `toc` hook) and four hooks. A template changes a hook by defining a
// function of the same name; otherwise the default below is used.
//
//   section(info, body)  One heading and the blocks up to the next heading of any level (the
//                        sections are not nested). `info`: `level` (integer), `title`
//                        (content), `tags` (array of strings, lower case), `props` (dictionary,
//                        keys upper case), `anchor` (string), `numbered` (false for UNNUMBERED
//                        `t` and for the tags `frontmatter` and `backmatter`).
//                        An override MUST keep a `heading` carrying `label(info.anchor)`:
//                        a link to a missing label fails the whole compile, and the reader
//                        finds the page of a heading by that label.
//   scene-break()        A horizontal rule.
//   epigraph(body)       A quote that is the first block of a level-1 section.
//   toc(depth)           Contents standing in the text, `depth` a positive integer.
//
// Keep `heading` elements, so that `outline` and the PDF's bookmarks work.
```

A minimal `template.typ`:

```typst
#let template(doc, body) = {
  set page(paper: "a4", numbering: "1")
  if doc.title != "" { text(size: 20pt, weight: "bold", doc.title) }
  body
}
```

## Adapting a community template

Packages cannot be used: `#import "@preview/..."` fails to compile, and the error is shown. To adapt
a template from Typst Universe or elsewhere:

1. Copy its source files into your template's folder, keeping its licence file with them.
2. Replace every `@preview/...` import with a relative path to a copy in the folder (do the same for
   the packages it depends on), or remove the feature.
3. Write `template.typ` with `#let template(doc, body)`, passing `doc.title`, `doc.author` and the
   `doc.meta` values to the community template's own function.
4. Keep `heading` elements and their labels (see `section` above), or links and the contents panel
   will not work.
5. Only the fonts that come with the app are available; no system font is read.
