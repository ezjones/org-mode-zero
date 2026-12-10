// The Letter template (API v1, see en.typ): a traditional block letter on Letter with 1 in
// margins. The sender at the top right, then the date, the recipient (the TO lines in order),
// the title as a subject line if there is one, the letter as written (its "Dear" paragraph
// opens it and its last paragraph closes it), and room to sign over the author's name. The
// numbers match the template's tokens.

#let ink = rgb("#1a1a1a")
#let muted = rgb("#555555")

#let scene-break() = align(center)[\*#h(0.8em)\*#h(0.8em)\*]

#let values(doc, key) = doc.meta.at(key, default: ()).filter(v => v != "")

// One value a line.
#let lines(parts) = parts.map(p => [#p]).join(linebreak())

#let head(doc) = {
  set par(spacing: 0.8em)
  let sender = ()
  for key in ("ADDRESS", "PHONE", "EMAIL", "WEBSITE", "LINKEDIN") { sender += values(doc, key) }
  if doc.author != "" or sender.len() > 0 {
    block(width: 100%, below: 2em, align(right, {
      if doc.author != "" { par(text(size: 14pt, doc.author)) }
      if sender.len() > 0 { par(text(size: 10pt, fill: muted, lines(sender))) }
    }))
  }
  let date = values(doc, "DATE")
  if date.len() > 0 { block(below: 1.6em, date.join(" ")) }
  let to = values(doc, "TO")
  if to.len() > 0 { block(below: 1.8em, lines(to)) }
  if doc.title != "" { block(below: 1.4em, strong(doc.title)) }
}

#let signature(doc) = if doc.author != "" {
  block(above: 3.6em, breakable: false, doc.author)
}

#let template(doc, body) = {
  set page(width: 612pt, height: 792pt, margin: 72pt)
  // A line box of 1em, so that the leading gives a line pitch of 1.35em.
  set text(font: "EB Garamond", size: 12pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em)
  set par(justify: false, leading: 0.35em, spacing: 1em)

  show heading: set text(size: 12pt, weight: "bold")
  show heading: set block(above: 1.4em, below: 0.8em, sticky: true)
  set list(indent: 1.2em, body-indent: 0.6em, marker: ([•], [–]))
  set enum(indent: 1.2em, body-indent: 0.6em)
  show raw: set text(font: "IBM Plex Mono", size: 0.95em)
  set table(inset: (x: 8pt, y: 4pt), align: left, stroke: (x, y) => (top: 0.5pt + muted))
  set footnote.entry(gap: 0.4em, indent: 0pt)
  show footnote.entry: set text(size: 9pt)

  head(doc)
  body
  signature(doc)
}
