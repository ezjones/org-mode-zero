// The Novel template (API v1, see en.typ): a trade paperback interior on 6 x 9 in, after
// Jan Tschichold's Penguin Composition Rules (justified old-style serif with small indents,
// no indent after a break, quiet centred headings, letterspaced small-capital running
// heads). The page size, text size and line pitch match the template's tokens; the margins
// average the token's, wider at the binding.
//
// Headings: level 1 is a chapter, unless tagged `part` (its level-2 headings are then the
// chapters), `frontmatter` or `backmatter`. A front-matter heading also tagged `copyright`,
// `dedication` or `epigraph` is set as that page, without its title.

#let ink = rgb("#141414")
#let hairline = 0.5pt + rgb("#8a8a8a")
#let indent = 1.4em
#let ornament = "❦"

// What the `section` hook needs and is not handed.
#let contents-depth = state("novel-contents", "default")
#let in-part = state("novel-part", false)
#let main-started = state("novel-main-started", false)
#let part-number = counter("novel-part-number")
#let chapter-number = counter("novel-chapter-number")

// A page that carries no running head and no page number.
#let opening = [#metadata("opening")<novel-opening>]

#let tracked(body) = text(tracking: 0.12em, smallcaps(all: true, body))

// A number in English words up to ninety-nine; figures beyond, and in other languages.
#let spelled(n) = {
  let ones = (
    "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve", "Thirteen",
    "Fourteen", "Fifteen", "Sixteen", "Seventeen", "Eighteen", "Nineteen",
  )
  let tens = ("Twenty", "Thirty", "Forty", "Fifty", "Sixty", "Seventy", "Eighty", "Ninety")
  if text.lang != "en" or n < 1 or n > 99 { return str(n) }
  if n < 20 { return ones.at(n - 1) }
  let ten = tens.at(calc.quo(n, 10) - 2)
  if calc.rem(n, 10) == 0 { ten } else { ten + "-" + lower(ones.at(calc.rem(n, 10) - 1)) }
}

// The first words of the section's first paragraph in small capitals. A paragraph that
// opens on anything but plain text (a quotation mark, say) is left as it is.
#let lead-in(body) = {
  if not body.has("children") { return body }
  let parts = body.children
  let skipped = (metadata, parbreak, block, [ ].func())
  let at = parts.position(p => p.func() not in skipped)
  if at == none or parts.at(at).func() != text { return body }
  let words = parts.at(at).text.split(" ")
  let count = calc.min(3, words.len())
  let rest = words.slice(count).join(" ")
  // An apostrophe or a hyphen is a part of its own: a word that runs on past the text is
  // taken whole.
  let end = at + 1
  if count == words.len() and words.last() != "" {
    while end < parts.len() and parts.at(end).func() in (text, smartquote) { end += 1 }
  }
  let lead = (text(words.slice(0, count).join(" ")), ..parts.slice(at + 1, end)).join()
  let first = [#text(tracking: 0.04em, smallcaps(lead))#if rest != none [ #text(rest)]]
  (..parts.slice(0, at), first, ..parts.slice(end)).join()
}

// The heading element itself (kept for the contents, links and the reader), with its label.
#let titled(info, outlined: true) = {
  let it = heading(level: info.level, numbering: none, outlined: outlined, info.title)
  if info.anchor == "" { it } else [#it#label(info.anchor)]
}

// A chapter's, part's or matter's title, centred; it is the first text of its page.
#let display(info, size, style) = {
  show heading: it => block(width: 100%, below: 0pt, {
    set align(center)
    set par(justify: false, leading: 0.35em, first-line-indent: 0pt)
    text(size: size, weight: "regular", style: style, hyphenate: false, it.body)
  })
  titled(info)
}

// Before the first part or chapter: the contents, if asked for, then page one, on a right-hand
// page.
#let begin-main() = context {
  if main-started.get() { return }
  let depth = contents-depth.get()
  if type(depth) == int {
    opening
    v(48pt)
    show heading: it => block(width: 100%, below: 2.4em, align(center, text(size: 13pt, weight: "regular", tracked(it.body))))
    outline(depth: depth)
  }
  pagebreak(weak: true, to: "odd")
  main-started.update(true)
  [#metadata("main")<novel-main>]
  counter(page).update(1)
}

#let part-page(info, body) = {
  // A part opens on a right-hand page: the first through `begin-main`, a later one here.
  context if main-started.get() {
    [#metadata("before")<novel-before-part>]
    pagebreak(weak: true, to: "odd")
  }
  pagebreak(weak: true)
  begin-main()
  opening
  [#metadata("part")<novel-part>]
  v(150pt)
  display(info, 24pt, "normal")
  if info.numbered {
    part-number.step()
    block(above: 18pt, width: 100%, align(center, context tracked[Part #spelled(part-number.get().first())]))
  }
  block(above: 36pt, width: 100%, body)
  // Its back is blank. Both breaks are strong, and the page between is marked as bare.
  pagebreak()
  opening
  pagebreak()
}

#let chapter(info, body) = {
  pagebreak(weak: true)
  begin-main()
  opening
  counter(footnote).update(0)
  v(72pt)
  display(info, 19pt, "italic")
  // The number stands under the title.
  if info.numbered {
    chapter-number.step()
    block(above: 14pt, width: 100%, align(center, context tracked(spelled(chapter-number.get().first()))))
  }
  v(40pt)
  lead-in(body)
}

// Front and back matter: a page to itself, unnumbered.
#let matter(info, body) = {
  pagebreak(weak: true)
  opening
  let role = ("copyright", "dedication", "epigraph").find(r => r in info.tags and "frontmatter" in info.tags)
  if role == none {
    v(48pt)
    display(info, 16pt, "italic")
    v(30pt)
    body
    return
  }
  {
    show heading: none
    titled(info, outlined: false)
  }
  if role == "copyright" {
    align(bottom, {
      set text(size: 8.5pt)
      set par(justify: false, first-line-indent: 0pt, spacing: 1em)
      body
    })
  } else {
    v(120pt)
    set align(center)
    set par(justify: false, first-line-indent: 0pt, spacing: 1em)
    if role == "dedication" { emph(body) } else { body }
  }
}

#let section(info, body) = {
  let aside = "frontmatter" in info.tags or "backmatter" in info.tags
  let part = "part" in info.tags and not aside
  if info.level == 1 {
    in-part.update(part)
    if aside { matter(info, body) } else if part { part-page(info, body) } else { chapter(info, body) }
  } else {
    // A level-2 heading is a chapter inside a part, and a subheading anywhere else.
    context if info.level == 2 and in-part.get() {
      chapter(info, body)
    } else {
      titled(info)
      body
    }
  }
}

#let scene-break() = block(above: 1.4em, below: 1.4em, width: 100%, sticky: true, align(center, text(size: 13pt, ornament)))

#let epigraph(body) = block(width: 100%, inset: (x: 2.4em), below: 2em, {
  set text(size: 10pt, style: "italic")
  set par(justify: false, first-line-indent: 0pt, spacing: 0.8em)
  body
})

// A title or author is a string, which Typst sets with straight quotes: curl the
// apostrophes (and closing quotes) that follow a letter.
#let curl(s) = s.replace(regex("\\p{L}'"), m => m.text.trim("'", at: end) + "’")

#let title-page(doc) = {
  if doc.title == "" { return }
  opening
  set align(center)
  set par(justify: false, leading: 0.4em, first-line-indent: 0pt)
  set text(hyphenate: false)
  v(96pt)
  par(text(size: 28pt, curl(doc.title)))
  let subtitle = doc.meta.at("SUBTITLE", default: ()).join(" ")
  if subtitle != none and subtitle != "" { block(above: 20pt, text(size: 13pt, style: "italic", curl(subtitle))) }
  block(above: 28pt, line(length: 40pt, stroke: hairline))
  if doc.author != "" { align(bottom, block(below: 24pt, text(size: 14pt, tracked(curl(doc.author))))) }
  pagebreak(weak: true)
}

// Whether the page being set has a running head and a number: not before the first part or
// chapter, and not where a title page, part, chapter or matter opens.
#let furnished() = {
  let page = here().page()
  let main = query(<novel-main>)
  if main.len() > 0 and page < main.first().location().page() { return false }
  // The blank left-hand page that may stand before a later part.
  let parts = query(<novel-part>)
  let blank = query(<novel-before-part>).any(before => {
    let part = parts.find(p => p.location().page() >= before.location().page())
    part != none and before.location().page() < page and page < part.location().page()
  })
  not blank and not query(<novel-opening>).any(m => m.location().page() == page)
}

#let template(doc, body) = {
  // The author over the left-hand pages, the title over the right-hand ones.
  let running = context if furnished() {
    let name = if calc.even(here().page()) and doc.author != "" { doc.author } else { doc.title }
    align(center, text(size: 9pt, hyphenate: false, tracked(curl(name))))
  }
  let folio = context if furnished() {
    align(center, text(size: 9.5pt, number-type: "old-style", str(counter(page).get().first())))
  }
  set page(
    width: 432pt,
    height: 648pt,
    margin: (inside: 60pt, outside: 48pt, top: 64pt, bottom: 68pt),
    header: running,
    header-ascent: 22pt,
    footer: folio,
    footer-descent: 24pt,
  )
  // A line box of 1em, so that the leading gives a line pitch of 1.35em.
  set text(font: "EB Garamond", size: 11pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em, number-type: "old-style")
  set par(justify: true, leading: 0.35em, spacing: 0.35em, first-line-indent: indent)

  show heading: set text(weight: "regular", style: "italic", hyphenate: false)
  show heading: set block(above: 1.6em, below: 0.8em, sticky: true)
  show heading.where(level: 1): set text(size: 14pt)
  show heading.where(level: 2): set text(size: 12.5pt)
  show heading: set text(size: 11pt)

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
  show figure.caption: set text(size: 9pt, style: "italic")

  set footnote.entry(separator: line(length: 48pt, stroke: hairline), gap: 0.4em, indent: 0pt)
  show footnote.entry: set text(size: 8.5pt)

  set outline(indent: 1.4em)
  show outline.entry: set block(above: 0.8em)
  show outline.entry: set outline.entry(fill: none)

  contents-depth.update(doc.toc)
  title-page(doc)
  body
}
