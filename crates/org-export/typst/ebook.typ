// The Ebook template (API v1, see en.typ): a book for a tablet or phone, after the
// typography of the Standard Ebooks editions (a title page of its own; each chapter on a
// new screen with a centred opening; justified, hyphenated serif with small indents and no
// indent after a break; quiet furniture). The page is screen sized, 4.5 x 6.5 in, in large
// type; the numbers match the template's tokens. The EPUB takes its CSS from those tokens.

#let ink = rgb("#161616")
#let muted = rgb("#666666")
#let hairline = 0.5pt + rgb("#9a9a9a")
#let indent = 1.2em

#let chapter-number = counter("ebook-chapter-number")

#let tracked(body) = text(tracking: 0.1em, smallcaps(all: true, body))

// A title or author is a string, which Typst sets with straight quotes: curl the
// apostrophes (and closing quotes) that follow a letter.
#let curl(s) = s.replace(regex("\\p{L}'"), m => m.text.trim("'", at: end) + "’")

// The heading element itself (kept for the contents, links and the reader), with its label.
#let titled(info) = {
  let it = heading(level: info.level, numbering: none, info.title)
  if info.anchor == "" { it } else [#it#label(info.anchor)]
}

#let section(info, body) = {
  if info.level > 1 {
    titled(info)
    body
    return
  }
  // A chapter opening: a new page, its number, the title and a short rule.
  pagebreak(weak: true)
  v(40pt)
  if info.numbered {
    chapter-number.step()
    block(width: 100%, below: 14pt, align(center, context text(size: 11pt, fill: muted, tracked[Chapter #chapter-number.display()])))
  }
  {
    show heading: it => block(width: 100%, below: 0pt, sticky: true, {
      set align(center)
      set par(justify: false, leading: 0.35em, first-line-indent: 0pt)
      text(size: 21pt, style: "italic", hyphenate: false, it.body)
    })
    titled(info)
  }
  block(width: 100%, above: 18pt, below: 30pt, align(center, line(length: 36pt, stroke: hairline)))
  body
}

#let scene-break() = block(above: 1.4em, below: 1.4em, width: 100%, sticky: true, align(center, text(size: 15pt, "❦")))

#let epigraph(body) = block(width: 100%, inset: (x: 1.6em), below: 1.8em, {
  set text(size: 12pt, style: "italic")
  set par(justify: false, first-line-indent: 0pt, spacing: 0.7em)
  body
})

#let title-page(doc) = {
  if doc.title == "" and doc.author == "" { return }
  let subtitle = doc.meta.at("SUBTITLE", default: ()).filter(v => v != "").join(" ")
  {
    set align(center)
    set par(justify: false, leading: 0.35em, spacing: 1em, first-line-indent: 0pt)
    set text(hyphenate: false)
    v(88pt)
    if doc.title != "" { par(text(size: 28pt, curl(doc.title))) }
    if subtitle != none { par(text(size: 14pt, style: "italic", fill: muted, curl(subtitle))) }
    block(above: 24pt, below: 24pt, line(length: 36pt, stroke: hairline))
    if doc.author != "" { block(tracked(curl(doc.author))) }
  }
  pagebreak(weak: true)
}

#let template(doc, body) = {
  // No number on the title page.
  let folio = context if here().page() > 1 {
    align(center, text(size: 10pt, fill: muted, str(here().page())))
  }
  set page(width: 324pt, height: 468pt, margin: 30pt, footer: folio, footer-descent: 8pt)
  // A line box of 1em, so that the leading gives a line pitch of 1.45em.
  set text(font: "EB Garamond", size: 13.5pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em)
  set par(justify: true, leading: 0.45em, spacing: 0.45em, first-line-indent: indent)

  show heading: set text(size: 13.5pt, weight: "regular", style: "italic", hyphenate: false)
  show heading: set block(above: 1.6em, below: 0.9em, sticky: true)
  show heading.where(level: 2): set text(size: 16pt)

  set list(indent: 0.6em, body-indent: 0.5em, marker: ([•], [–]))
  set enum(indent: 0.6em, body-indent: 0.5em)
  set terms(hanging-indent: indent)
  show list: set block(above: 0.9em, below: 0.9em)
  show enum: set block(above: 0.9em, below: 0.9em)
  show terms: set block(above: 0.9em, below: 0.9em)

  show link: set text(fill: rgb("#24527a"))
  show raw: set text(font: "IBM Plex Mono", size: 1.05em)
  show raw.where(block: true): it => block(width: 100%, above: 1em, below: 1em, inset: (left: indent), it)

  // A letter or a verse quoted in the text.
  show quote.where(block: true): it => block(width: 100%, above: 1em, below: 1em, inset: (x: indent), {
    set par(first-line-indent: 0pt, spacing: 0.7em)
    it.body
  })

  set table(inset: (x: 5pt, y: 4pt), align: left, stroke: (x, y) => (top: hairline))
  show table: it => block(stroke: (bottom: hairline), text(size: 11pt, it))
  set figure(gap: 0.8em)
  show figure: set block(above: 1.4em, below: 1.4em, breakable: false)
  show figure.caption: set text(size: 10.5pt, style: "italic")

  set footnote.entry(separator: line(length: 36pt, stroke: hairline), gap: 0.4em, indent: 0pt)
  show footnote.entry: set text(size: 10pt)

  set outline(indent: 1em)
  show outline.entry: set block(above: 0.7em)

  title-page(doc)
  if type(doc.toc) == int {
    outline(depth: doc.toc)
    pagebreak(weak: true)
  }
  body
}
