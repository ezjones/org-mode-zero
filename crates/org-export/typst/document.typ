// The Document template (API v1, see en.typ): a plain report on A4, after KOMA-Script's
// `scrartcl` and the page rules of Butterick's "Practical Typography" (a measure of about
// 80 characters, few heading sizes, thin rules). The numbers match the template's tokens.

#let ink = rgb("#1a1a1a")
#let muted = rgb("#5f5f5f")
#let hairline = 0.5pt + rgb("#c9c9c9")
#let wash = rgb("#f4f3f0")

#let scene-break() = block(above: 1.8em, below: 1.8em, width: 100%, align(center, line(length: 18%, stroke: hairline)))

// A keyword's values as one line, or none.
#let keyword(doc, key, sep) = {
  let values = doc.meta.at(key, default: ()).filter(v => v != "")
  if values.len() > 0 { values.join(sep) }
}

#let title-block(doc) = {
  let subtitle = keyword(doc, "SUBTITLE", " ")
  let byline = (if doc.author != "" { doc.author }, keyword(doc, "DATE", ", "), keyword(doc, "EMAIL", ", "))
    .filter(v => v != none)
  if doc.title == "" and subtitle == none and byline.len() == 0 { return }
  block(width: 100%, below: 2.4em, inset: (bottom: 1.2em), stroke: (bottom: 1pt + ink), {
    set par(leading: 0.25em, spacing: 0.8em)
    if doc.title != "" { par(text(size: 24pt, weight: "bold", doc.title)) }
    if subtitle != none { par(text(size: 14pt, style: "italic", fill: muted, subtitle)) }
    if byline.len() > 0 { block(above: 1.1em, text(size: 10.5pt, fill: muted, byline.join([#h(0.6em)·#h(0.6em)]))) }
  })
}

#let template(doc, body) = {
  set page(paper: "a4", margin: 85.04pt, numbering: "1", number-align: center)
  // A line box of 1em, so that the leading gives a line pitch of 1.45em.
  set text(font: "EB Garamond", size: 11.5pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em)
  set par(justify: false, leading: 0.45em, spacing: 1.05em)

  show heading: set text(fill: ink, weight: "bold")
  show heading: set par(leading: 0.25em)
  show heading: set block(above: 1.6em, below: 0.8em)
  show heading.where(level: 1): set text(size: 17pt)
  show heading.where(level: 1): set block(above: 2em, below: 1em)
  show heading.where(level: 2): set text(size: 13.5pt)
  show heading.where(level: 3): set text(size: 11.5pt)
  show heading: it => if it.level > 3 { text(weight: "regular", style: "italic", it) } else { it }

  set list(indent: 0.4em, body-indent: 0.7em, marker: ([•], [–]))
  set enum(indent: 0.4em, body-indent: 0.7em)
  set terms(hanging-indent: 1.6em)

  show link: set text(fill: rgb("#24527a"))

  show raw: set text(font: "IBM Plex Mono", size: 1.05em)
  show raw.where(block: true): it => block(width: 100%, fill: wash, radius: 2pt, inset: (x: 10pt, y: 8pt), it)

  show quote.where(block: true): it => block(
    width: 100%,
    inset: (left: 1.1em, y: 0.2em),
    stroke: (left: 2pt + rgb("#b5b5b5")),
    text(fill: rgb("#3d3d3d"), it.body),
  )

  // Rules above, below and between rows; a header's rows are bold.
  set table(inset: (x: 9pt, y: 5pt), align: left, stroke: (x, y) => (top: if y == 0 { 1pt + ink } else { hairline }))
  show table: it => {
    let head = it.children.find(c => c.func() == table.header)
    let rows = if head == none { 0 } else { calc.quo(head.children.len(), it.columns.len()) }
    show table.cell: cell => if cell.y < rows { strong(cell) } else { cell }
    block(stroke: (bottom: 1pt + ink), it)
  }

  set figure(gap: 0.9em)
  show figure: set block(above: 1.6em, below: 1.6em, breakable: false)
  show figure.where(kind: table): set figure.caption(position: top)
  show figure.caption: set text(size: 9.5pt, fill: muted)

  set footnote.entry(separator: line(length: 25%, stroke: hairline), gap: 0.5em)
  show footnote.entry: set text(size: 9pt)

  set outline(indent: 1.4em)
  show outline: set text(fill: ink)
  show outline.entry: set block(above: 0.5em)
  show outline.entry.where(level: 1): set text(weight: "bold")
  show outline.entry.where(level: 1): set block(above: 0.9em)

  title-block(doc)
  // "default" is no contents; `#+TOC` in the text places its own.
  if type(doc.toc) == int { outline(depth: doc.toc) }
  body
}
