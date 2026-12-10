// The Short story template (API v1, see en.typ): one finished story to share, on Letter,
// after the single-story booklets of "One Story" magazine (a sunk, centred title and byline
// on page one; a book page of justified serif with small indents; an ornament at each scene
// break; a quiet small-capital running head from page two). The numbers match the
// template's tokens.

#let ink = rgb("#161616")
#let muted = rgb("#5a5a5a")
#let hairline = 0.5pt + rgb("#9a9a9a")
#let indent = 1.4em

#let tracked(body) = text(tracking: 0.12em, smallcaps(all: true, body))

// A title or author is a string, which Typst sets with straight quotes: curl the
// apostrophes (and closing quotes) that follow a letter.
#let curl(s) = s.replace(regex("\\p{L}'"), m => m.text.trim("'", at: end) + "’")

#let scene-break() = block(above: 1.5em, below: 1.5em, width: 100%, sticky: true, align(center, text(size: 14pt, "❦")))

#let epigraph(body) = block(width: 100%, inset: (x: 2.4em), below: 2em, {
  set text(size: 10.5pt, style: "italic")
  set par(justify: false, first-line-indent: 0pt, spacing: 0.8em)
  body
})

#let title-block(doc) = {
  let subtitle = doc.meta.at("SUBTITLE", default: ()).filter(v => v != "").join(" ")
  if doc.title == "" and doc.author == "" { return }
  block(width: 100%, above: 0pt, below: 3.2em, {
    set align(center)
    set par(justify: false, leading: 0.35em, spacing: 1em, first-line-indent: 0pt)
    set text(hyphenate: false)
    v(54pt)
    if doc.title != "" { par(text(size: 26pt, curl(doc.title))) }
    if subtitle != none { par(text(size: 13pt, style: "italic", fill: muted, curl(subtitle))) }
    if doc.author != "" { block(above: 1.5em, tracked(curl(doc.author))) }
    block(above: 2em, line(length: 40pt, stroke: hairline))
  })
}

#let template(doc, body) = {
  let running = context if here().page() > 1 and doc.title != "" {
    align(center, text(size: 9.5pt, fill: muted, hyphenate: false, tracked(curl(doc.title))))
  }
  set page(width: 612pt, height: 792pt, margin: 108pt, header: running, header-ascent: 30pt, numbering: "1", number-align: center)
  // A line box of 1em, so that the leading gives a line pitch of 1.45em.
  set text(font: "EB Garamond", size: 12pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em, number-type: "old-style")
  set par(justify: true, leading: 0.45em, spacing: 0.45em, first-line-indent: indent)

  show heading: set text(size: 12pt, weight: "regular", style: "italic", hyphenate: false)
  show heading: set align(center)
  show heading: set block(above: 2em, below: 1.2em, sticky: true)
  show heading.where(level: 1): set text(size: 14pt)

  set list(indent: indent, body-indent: 0.6em, marker: ([•], [–]))
  set enum(indent: indent, body-indent: 0.6em)
  set terms(hanging-indent: indent)
  show list: set block(above: 0.9em, below: 0.9em)
  show enum: set block(above: 0.9em, below: 0.9em)
  show terms: set block(above: 0.9em, below: 0.9em)

  show raw: set text(font: "IBM Plex Mono", size: 1.05em)
  show raw.where(block: true): it => block(width: 100%, above: 1em, below: 1em, inset: (left: indent), it)

  // A letter or a verse quoted in the story.
  show quote.where(block: true): it => block(width: 100%, above: 1em, below: 1em, inset: (x: indent), {
    set par(first-line-indent: 0pt, spacing: 0.7em)
    it.body
  })

  set table(inset: (x: 8pt, y: 4pt), align: left, stroke: (x, y) => (top: hairline))
  show table: it => block(stroke: (bottom: hairline), it)
  set figure(gap: 0.8em)
  show figure: set block(above: 1.4em, below: 1.4em, breakable: false)
  show figure.caption: set text(size: 9.5pt, style: "italic")

  set footnote.entry(separator: line(length: 48pt, stroke: hairline), gap: 0.4em, indent: 0pt)
  show footnote.entry: set text(size: 9pt)

  title-block(doc)
  if type(doc.toc) == int { outline(depth: doc.toc) }
  body
}
