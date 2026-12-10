// The Resume, modern template (API v1, see en.typ): our own accent-led design on Letter with
// 0.75 in margins. The name large in the accent colour over a heavy rule, section heads in the
// accent, and for each entry its dates in a left gutter beside the role, organisation and
// place, with what was done set in under the role. Text stays in reading order, so that
// applicant-tracking software reads it. The numbers match the template's tokens.

#let ink = rgb("#1c2024")
#let muted = rgb("#52595f")
#let accent = rgb("#0f6b66")
#let gutter = 92pt
#let gap = 14pt

#let scene-break() = line(length: 100%, stroke: 0.6pt + accent)

#let prop(info, key) = info.props.at(key, default: "").trim()

// A section whose body is nothing but plain lists: skills, set as a compact run of lines.
#let only-lists(body) = {
  if body.func() == list { return true }
  if not body.has("children") { return false }
  let skipped = (metadata, parbreak, [ ].func())
  let parts = body.children.filter(p => p.func() not in skipped)
  parts.len() > 0 and parts.all(p => p.func() == list or (p.has("children") and only-lists(p)))
}

// What stands beside the dates gutter.
#let inset-body(body) = block(width: 100%, inset: (left: gutter + gap), body)

#let section(info, body) = {
  let it = heading(level: info.level, numbering: none, info.title)
  let titled = if info.anchor == "" { it } else [#it#label(info.anchor)]
  if info.level == 1 {
    titled
    if only-lists(body) {
      set list(marker: none, indent: 0pt, body-indent: 0pt, spacing: 0.6em)
      inset-body(body)
    } else {
      inset-body(body)
    }
    return
  }
  if info.level > 2 {
    inset-body({ titled; body })
    return
  }
  // An entry: kept with the first lines of what was done.
  let dates = prop(info, "DATES")
  let place = (prop(info, "ORG"), prop(info, "LOCATION")).filter(p => p != "")
  block(width: 100%, above: 1.1em, below: 0.5em, breakable: false, sticky: true, grid(
    columns: (gutter, 1fr),
    column-gutter: gap,
    text(size: 9pt, fill: accent, weight: "bold", dates),
    {
      set block(spacing: 0.4em)
      titled
      if place.len() > 0 { block(text(fill: muted, place.join(" · "))) }
    },
  ))
  // Typst's body of an entry may be empty.
  if body != [] { inset-body(body) }
}

#let header-block(doc) = {
  let contact = ()
  for key in ("EMAIL", "PHONE", "ADDRESS", "WEBSITE", "LINKEDIN") {
    contact += doc.meta.at(key, default: ()).filter(v => v != "")
  }
  if doc.title == "" and contact.len() == 0 { return }
  block(width: 100%, below: 1.6em, inset: (bottom: 10pt), stroke: (bottom: 3pt + accent), {
    set par(justify: false, leading: 0.45em, spacing: 0.8em)
    if doc.title != "" { par(text(size: 28pt, weight: "bold", fill: accent, doc.title)) }
    let subtitle = doc.meta.at("SUBTITLE", default: ()).filter(v => v != "").join(" ")
    if subtitle != none { par(text(size: 12pt, subtitle)) }
    // Each part of the contact line stays whole.
    if contact.len() > 0 { par(text(size: 9pt, fill: muted, contact.map(c => box[#c]).join([#h(0.6em)|#h(0.6em) ]))) }
  })
}

#let template(doc, body) = {
  set page(width: 612pt, height: 792pt, margin: 54pt)
  // A line box of 1em, so that the leading gives a line pitch of 1.35em.
  set text(font: "Atkinson Hyperlegible", size: 10pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em)
  set par(justify: false, leading: 0.35em, spacing: 0.6em)

  show heading: set text(size: 10pt, weight: "bold")
  show heading: set block(above: 0pt, below: 0pt)
  show heading.where(level: 1): it => block(width: 100%, above: 1.6em, below: 0.8em, sticky: true, {
    text(size: 11pt, fill: accent, tracking: 0.1em, upper(it.body))
    h(8pt)
    box(width: 1fr, line(length: 100%, stroke: 0.5pt + accent))
  })
  show heading.where(level: 2): set text(size: 11pt)
  show heading.where(level: 3): set block(above: 0.8em, below: 0.4em, sticky: true)

  set list(indent: 0pt, body-indent: 0.6em, spacing: 0.45em, marker: (text(fill: accent)[•], [–]))
  set enum(indent: 0pt, body-indent: 0.6em, spacing: 0.45em)
  set terms(hanging-indent: 1.4em)
  show link: set text(fill: accent)
  show raw: set text(font: "IBM Plex Mono", size: 1.05em)
  set table(inset: (x: 6pt, y: 3pt), align: left, stroke: (x, y) => (top: 0.4pt + muted))

  header-block(doc)
  body
}
