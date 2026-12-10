// Org Mode Zero Typst API v1: what every template, built-in or user, is written against.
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

#let en-section(info, body) = {
  let it = if info.numbered {
    heading(level: info.level, info.title)
  } else {
    heading(level: info.level, numbering: none, info.title)
  }
  if info.anchor == "" { it } else [#it#label(info.anchor)]
  body
}

#let en-scene-break() = {
  v(0.8em)
  align(center)[\*#h(0.8em)\*#h(0.8em)\*]
  v(0.8em)
}

#let en-epigraph(body) = quote(block: true, emph(body))

#let en-toc(depth) = outline(depth: depth)

// The hooks the body calls: `tpl`'s own where it defines them.
#let en-hooks(tpl) = {
  let own = dictionary(tpl)
  (
    section: own.at("section", default: en-section),
    scene-break: own.at("scene-break", default: en-scene-break),
    epigraph: own.at("epigraph", default: en-epigraph),
    toc: own.at("toc", default: en-toc),
  )
}
