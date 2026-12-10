// The Report template (API v1, see en.typ): a numbered report on A4, after KOMA-Script's
// `scrreprt` (sans headings with plain "1.1" numbers over a serif text, a title block and
// contents ahead of the body, captions above tables and below figures). The numbers match
// the template's tokens.

#let ink = rgb("#1a1a1a")
#let muted = rgb("#5f5f5f")
#let accent = rgb("#1f3a52")
#let hairline = 0.5pt + rgb("#c4cbd2")
#let wash = rgb("#f2f4f6")
#let sans = "Atkinson Hyperlegible"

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
  block(width: 100%, below: 2.4em, inset: (bottom: 1.2em), stroke: (bottom: 1pt + accent), {
    set par(justify: false, leading: 0.3em, spacing: 0.9em)
    set text(font: sans, hyphenate: false)
    if doc.title != "" { par(text(size: 25pt, weight: "bold", fill: accent, doc.title)) }
    if subtitle != none { par(text(size: 13pt, fill: muted, subtitle)) }
    if byline.len() > 0 { block(above: 1.4em, text(size: 9.5pt, fill: muted, byline.join([#h(0.6em)·#h(0.6em)]))) }
  })
}

// The contents, and the body on a fresh page; nothing for a report without headings.
#let front-contents(depth) = context {
  if query(heading.where(outlined: true)).len() == 0 { return }
  outline(depth: depth)
  pagebreak(weak: true)
}

#let template(doc, body) = {
  // The running head names the report from page two on.
  let running = context if here().page() > 1 and doc.title != "" {
    set text(font: sans, size: 8.5pt, fill: muted)
    block(width: 100%, inset: (bottom: 5pt), stroke: (bottom: hairline), align(right, doc.title))
  }
  set page(paper: "a4", margin: 70.87pt, header: running, numbering: "1", number-align: center)
  // A line box of 1em, so that the leading gives a line pitch of 1.4em.
  set text(font: "EB Garamond", size: 11pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em)
  set par(justify: false, leading: 0.4em, spacing: 1em)

  // The `section` hook passes `numbering: none` for an unnumbered heading.
  set heading(numbering: "1.1")
  show heading: set text(font: sans, fill: accent, weight: "bold", hyphenate: false)
  show heading: set par(leading: 0.3em)
  show heading: set block(above: 1.7em, below: 0.9em, sticky: true)
  show heading.where(level: 1): set text(size: 16pt)
  show heading.where(level: 1): set block(above: 2.1em, below: 1.1em)
  show heading.where(level: 2): set text(size: 12.5pt)
  show heading.where(level: 3): set text(size: 11pt)

  set list(indent: 0.4em, body-indent: 0.7em, marker: (text(fill: accent)[•], [–]))
  set enum(indent: 0.4em, body-indent: 0.7em)
  set terms(hanging-indent: 1.6em)

  show link: set text(fill: accent)

  show raw: set text(font: "IBM Plex Mono", size: 1.05em)
  show raw.where(block: true): it => block(width: 100%, fill: wash, radius: 2pt, inset: (x: 10pt, y: 8pt), it)

  show quote.where(block: true): it => block(width: 100%, inset: (left: 1.1em, y: 0.2em), stroke: (left: 2pt + accent), it.body)

  // Rules above, below and between rows; a header's rows are bold on a wash.
  set table(inset: (x: 9pt, y: 5pt), align: left, stroke: (x, y) => (top: if y == 0 { 1pt + accent } else { hairline }))
  show table: it => {
    let head = it.children.find(c => c.func() == table.header)
    let rows = if head == none { 0 } else { calc.quo(head.children.len(), it.columns.len()) }
    show table.cell: cell => if cell.y < rows { strong(cell) } else { cell }
    block(stroke: (bottom: 1pt + accent), it)
  }

  set figure(gap: 0.9em)
  show figure: set block(above: 1.7em, below: 1.7em, breakable: false)
  show figure.where(kind: table): set figure.caption(position: top)
  show figure.caption: set text(font: sans, size: 9pt, fill: muted)

  set footnote.entry(separator: line(length: 25%, stroke: hairline), gap: 0.5em)
  show footnote.entry: set text(size: 9pt)

  set outline(indent: auto)
  show outline.entry: set block(above: 0.55em)
  show outline.entry.where(level: 1): set text(weight: "bold", fill: accent)
  show outline.entry.where(level: 1): set block(above: 1em)

  title-block(doc)
  // "default" is two levels; `#+TOC` in the text places its own.
  if doc.toc == "default" { front-contents(2) } else if type(doc.toc) == int { front-contents(doc.toc) }
  body
}
