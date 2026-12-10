// The Cover letter template (API v1, see en.typ): a job application's letter on Letter with
// 1 in margins, under a letterhead to go with the Resume, modern one: the name large in the
// accent colour, one contact line and a heavy rule; then the date, the recipient (the TO lines
// in order), the title as a subject line if there is one, the letter as written, and room to
// sign over the author's name. The numbers match the template's tokens.

#let ink = rgb("#1c2024")
#let muted = rgb("#52595f")
#let accent = rgb("#2f4b7c")

#let scene-break() = line(length: 100%, stroke: 0.6pt + accent)

#let values(doc, key) = doc.meta.at(key, default: ()).filter(v => v != "")

#let head(doc) = {
  set par(spacing: 0.8em)
  let contact = ()
  for key in ("ADDRESS", "PHONE", "EMAIL", "WEBSITE", "LINKEDIN") { contact += values(doc, key) }
  if doc.author != "" or contact.len() > 0 {
    block(width: 100%, below: 2.2em, inset: (bottom: 10pt), stroke: (bottom: 3pt + accent), {
      if doc.author != "" { par(text(size: 24pt, weight: "bold", fill: accent, doc.author)) }
      // Each part of the contact line stays whole.
      if contact.len() > 0 { par(text(size: 9pt, fill: muted, contact.map(c => box[#c]).join([#h(0.6em)|#h(0.6em) ]))) }
    })
  }
  let date = values(doc, "DATE")
  if date.len() > 0 { block(below: 1.6em, text(fill: muted, date.join(" "))) }
  let to = values(doc, "TO")
  if to.len() > 0 { block(below: 1.8em, to.map(p => [#p]).join(linebreak())) }
  if doc.title != "" { block(below: 1.4em, text(weight: "bold", fill: accent, doc.title)) }
}

#let signature(doc) = if doc.author != "" {
  block(above: 3.4em, breakable: false, doc.author)
}

#let template(doc, body) = {
  set page(width: 612pt, height: 792pt, margin: 72pt)
  // A line box of 1em, so that the leading gives a line pitch of 1.45em.
  set text(font: "Atkinson Hyperlegible", size: 11pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em)
  set par(justify: false, leading: 0.45em, spacing: 1em)

  show heading: set text(size: 11pt, weight: "bold", fill: accent)
  show heading: set block(above: 1.4em, below: 0.8em, sticky: true)
  set list(indent: 0.4em, body-indent: 0.6em, marker: (text(fill: accent)[•], [–]))
  set enum(indent: 0.4em, body-indent: 0.6em)
  show link: set text(fill: accent)
  show raw: set text(font: "IBM Plex Mono", size: 0.95em)
  set table(inset: (x: 8pt, y: 4pt), align: left, stroke: (x, y) => (top: 0.5pt + muted))
  set footnote.entry(gap: 0.4em, indent: 0pt)
  show footnote.entry: set text(size: 8.5pt)

  head(doc)
  body
  signature(doc)
}
