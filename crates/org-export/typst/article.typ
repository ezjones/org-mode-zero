// The Article template (API v1, see en.typ): a magazine long-read on a 7 x 10 in page, after
// the feature pages of The Atlantic (a centred headline, standfirst and byline; one column
// with open leading; short section heads; large pull quotes between rules; small captions).
// The numbers match the template's tokens.

#let ink = rgb("#1a1a1a")
#let muted = rgb("#5f5f5f")
#let accent = rgb("#2f5d8a")
#let hairline = 0.5pt + rgb("#c9c9c9")
#let wash = rgb("#f2f4f6")

#let scene-break() = block(above: 2em, below: 2em, width: 100%, align(center, text(fill: accent, [•#h(1em)•#h(1em)•])))

// The pull-quote rule already sets italics; the default hook's `emph` would turn them off.
#let epigraph(body) = quote(block: true, body)

// A keyword's values as one line, or none.
#let keyword(doc, key, sep) = {
  let values = doc.meta.at(key, default: ()).filter(v => v != "")
  if values.len() > 0 { values.join(sep) }
}

// The title and standfirst are strings, which Typst sets with straight quotes: curl the
// apostrophes (and closing quotes) that follow a letter.
#let curl(s) = s.replace(regex("\\p{L}'"), m => m.text.trim("'", at: end) + "’")

#let title-block(doc) = {
  let subtitle = keyword(doc, "SUBTITLE", " ")
  let byline = (
    if doc.author != "" { text(weight: "bold", fill: ink, doc.author) },
    keyword(doc, "DATE", ", "),
    keyword(doc, "EMAIL", ", "),
  ).filter(v => v != none)
  if doc.title == "" and subtitle == none and byline.len() == 0 { return }
  block(width: 100%, above: 0pt, below: 2.6em, {
    set align(center)
    set par(leading: 0.3em, spacing: 1.1em)
    set text(hyphenate: false)
    v(1.2em)
    if doc.title != "" { par(text(size: 30pt, weight: "bold", fill: accent, curl(doc.title))) }
    if subtitle != none { block(width: 88%, above: 1.2em, par(text(size: 15pt, style: "italic", fill: muted, curl(subtitle)))) }
    if byline.len() > 0 { block(above: 1.5em, text(size: 10pt, fill: muted, byline.join([#h(0.6em)·#h(0.6em)]))) }
    block(above: 1.6em, line(length: 48pt, stroke: 1.5pt + accent))
  })
}

#let template(doc, body) = {
  set page(width: 504pt, height: 720pt, margin: 43.2pt)
  // A line box of 1em, so that the leading gives a line pitch of 1.6em.
  set text(font: "Atkinson Hyperlegible", size: 12.5pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em)
  set par(justify: false, leading: 0.6em, spacing: 1.5em)

  show heading: set text(fill: accent, weight: "bold")
  show heading: set par(leading: 0.3em)
  show heading: set block(above: 1.9em, below: 1em)
  show heading.where(level: 1): set text(size: 17pt)
  show heading.where(level: 2): set text(size: 14pt)
  show heading.where(level: 3): set text(size: 12.5pt)
  show heading: it => if it.level > 3 { text(weight: "regular", style: "italic", it) } else { it }

  set list(indent: 0.4em, body-indent: 0.7em, marker: (text(fill: accent)[•], [–]))
  set enum(indent: 0.4em, body-indent: 0.7em)
  set terms(hanging-indent: 1.6em)

  show link: set text(fill: accent)
  show link: underline.with(stroke: 0.5pt + accent.lighten(50%), offset: 2pt)

  show raw: set text(font: "IBM Plex Mono", size: 1.05em)
  show raw.where(block: true): it => block(width: 100%, fill: wash, radius: 2pt, inset: (x: 10pt, y: 8pt), it)

  // Every block quote is a pull quote.
  show quote.where(block: true): it => block(
    width: 100%,
    above: 2em,
    below: 2em,
    inset: (x: 24pt, y: 16pt),
    stroke: (y: 1pt + accent),
    {
      set align(center)
      set par(leading: 0.4em, spacing: 0.9em)
      set text(size: 17pt, style: "italic", fill: accent, hyphenate: false)
      it.body
    },
  )

  set table(inset: (x: 8pt, y: 6pt), align: left, stroke: (x, y) => (top: if y == 0 { 1pt + accent } else { hairline }))
  show table: it => {
    let head = it.children.find(c => c.func() == table.header)
    let rows = if head == none { 0 } else { calc.quo(head.children.len(), it.columns.len()) }
    show table.cell: cell => if cell.y < rows { strong(cell) } else { cell }
    block(stroke: (bottom: 1pt + accent), it)
  }

  set figure(gap: 0.8em)
  show figure: set block(above: 2em, below: 2em, breakable: false)
  show figure.where(kind: table): set figure.caption(position: top)
  show figure.caption: set text(size: 9.5pt, fill: muted)
  show figure.caption: set par(leading: 0.45em)
  // A magazine caption: no "Figure 1:" before it.
  show figure.caption: it => block(width: 100%, align(left, it.body))

  set footnote.entry(separator: line(length: 48pt, stroke: 1pt + accent), gap: 0.6em)
  show footnote.entry: set text(size: 9pt, fill: muted)
  show footnote.entry: set par(leading: 0.45em)

  set outline(indent: 1.4em)
  show outline.entry: set text(fill: ink)
  show outline.entry: set block(above: 0.6em)

  title-block(doc)
  // "default" is no contents; `#+TOC` in the text places its own.
  if type(doc.toc) == int { outline(depth: doc.toc) }
  body
}
