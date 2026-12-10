// The Standard manuscript template (API v1, see en.typ): the submission format of William
// Shunn's "Proper Manuscript Format" (modern, monospaced) on Letter with 1 in margins:
// 12 pt, double spaced, ragged right. Page, margins, size and line pitch match the template's
// tokens; the indent is Shunn's half inch.
//
// Page one: the contact block (AUTHOR, ADDRESS, PHONE, EMAIL) top left, the word count top
// right, the title halfway down. Later pages are headed "Surname / Title / page". A scene
// break is a centred "#" and the story closes on "END".

#let indent = 0.5in

// The word count as an editor wants it: to the nearest hundred, or thousand at novel length.
#let about(words) = {
  let step = if words < 100 { 1 } else if words < 40000 { 100 } else { 1000 }
  calc.quo(words + calc.quo(step, 2), step) * step
}

// A title or author is a string and stays as typed, as typewriter copy does.
#let surname(author) = {
  let words = author.split(" ").filter(w => w != "")
  if words.len() > 0 { words.last() } else { "" }
}

#let scene-break() = block(width: 100%, above: 1em, below: 1em, sticky: true, align(center, "#"))

#let epigraph(body) = block(width: 100%, inset: (x: 2 * indent), body)

// The heading element itself (kept for the outline, links and the reader), with its label.
#let section(info, body) = {
  let it = heading(level: info.level, numbering: none, info.title)
  // A level-1 heading is a chapter: a new page, a third of the way down, but for the first
  // thing in the story.
  if info.level == 1 {
    context if query(selector(heading.where(level: 1)).before(here())).len() > 0 {
      pagebreak(weak: true)
      v(144pt)
    }
  }
  if info.anchor == "" { it } else [#it#label(info.anchor)]
  body
}

#let title-page(doc) = {
  let contact = (doc.author,)
  for key in ("ADDRESS", "PHONE", "EMAIL") { contact += doc.meta.at(key, default: ()) }
  place(top + left, {
    set par(leading: 0.2em, spacing: 0.2em, first-line-indent: 0pt)
    contact.filter(line => line != "").map(line => [#line]).join(linebreak())
  })
  place(top + right, "about " + str(about(doc.words)) + " words")
  // The title stands about halfway down the page.
  v(320pt)
  align(center, {
    set par(first-line-indent: 0pt)
    if doc.title != "" { par(doc.title) }
    if doc.author != "" { par("by " + doc.author) }
  })
  v(2em)
}

#let template(doc, body) = {
  let running = context {
    let page = here().page()
    if page > 1 {
      let parts = (surname(doc.author), doc.title, str(page)).filter(p => p != "")
      align(right, parts.join(" / "))
    }
  }
  set page(width: 612pt, height: 792pt, margin: 72pt, header: running, header-ascent: 24pt)
  // A line box of 1em, so that the leading gives a line pitch of 2em.
  set text(font: "IBM Plex Mono", size: 12pt, top-edge: 0.7em, bottom-edge: -0.3em, hyphenate: false)
  set par(justify: false, leading: 1em, spacing: 1em, first-line-indent: (amount: indent, all: true))
  // Typewriter copy: straight quotes.
  set smartquote(enabled: false)

  // Emphasis is set in italics (modern format); headings in the text's own size.
  show heading: set text(size: 12pt, weight: "regular")
  show heading: set block(above: 2em, below: 2em, sticky: true)
  show heading: set align(center)

  show raw: set text(font: "IBM Plex Mono", size: 1.25em)
  show raw.where(block: true): it => block(width: 100%, inset: (left: indent), it)

  show quote.where(block: true): it => block(width: 100%, above: 1em, below: 1em, inset: (x: indent), it.body)

  set list(indent: indent, marker: [-])
  set enum(indent: indent)
  set terms(hanging-indent: indent)
  set footnote.entry(indent: 0pt)
  show footnote.entry: set par(leading: 0.4em)
  show footnote.entry: set text(size: 10pt)

  title-page(doc)
  if type(doc.toc) == int { outline(depth: doc.toc) }
  body
  block(width: 100%, above: 2em, align(center, "END"))
}
