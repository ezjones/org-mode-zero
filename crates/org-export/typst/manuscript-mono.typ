// The Plain manuscript (mono) template (API v1, see en.typ): plan 11's first Manuscript
// look, a typewritten draft to read and mark up. Letter with 1 in margins, 12 pt mono,
// double spaced, a 2 em first-line indent, ragged right, page numbers at the foot. It has
// none of the submission format's marks (see manuscript.typ for those). The numbers match
// the template's tokens.

#let indent = 2em

#let title-block(doc) = {
  let subtitle = doc.meta.at("SUBTITLE", default: ()).filter(v => v != "").join(" ")
  if doc.title == "" and doc.author == "" { return }
  block(width: 100%, below: 4em, {
    set align(center)
    set par(first-line-indent: 0pt)
    if doc.title != "" { par(strong(doc.title)) }
    if subtitle != none { par(subtitle) }
    if doc.author != "" { par(doc.author) }
  })
}

#let template(doc, body) = {
  set page(width: 612pt, height: 792pt, margin: 72pt, numbering: "1", number-align: center)
  // A line box of 1em, so that the leading gives a line pitch of 2em.
  set text(font: "IBM Plex Mono", size: 12pt, top-edge: 0.7em, bottom-edge: -0.3em, hyphenate: false)
  set par(justify: false, leading: 1em, spacing: 1em, first-line-indent: (amount: indent, all: true))
  // Typewriter copy: straight quotes.
  set smartquote(enabled: false)

  // Headings in the text's own size.
  show heading: set text(size: 12pt, weight: "bold")
  show heading: set block(above: 2em, below: 1em, sticky: true)

  show raw: set text(font: "IBM Plex Mono", size: 1.25em)
  show raw.where(block: true): it => block(width: 100%, inset: (left: indent), it)

  show quote.where(block: true): it => block(width: 100%, above: 1em, below: 1em, inset: (x: indent), it.body)

  set list(indent: indent, marker: [-])
  set enum(indent: indent)
  set terms(hanging-indent: indent)
  set footnote.entry(indent: 0pt)
  show footnote.entry: set par(leading: 0.4em)
  show footnote.entry: set text(size: 10pt)

  title-block(doc)
  if type(doc.toc) == int { outline(depth: doc.toc) }
  body
}
