// The Resume, classic template (API v1, see en.typ): a one-column resume on Letter with 0.75 in
// margins, after the layout career offices recommend (Harvard's and MIT's resume guides):
// the name and a contact line centred, ruled section heads, and for each entry the role and
// dates on one line, the organisation and place under it, then what was done. One column of
// plain text in reading order, so that applicant-tracking software reads it. The numbers
// match the template's tokens.

#let ink = rgb("#1a1a1a")
#let muted = rgb("#4d4d4d")
#let hairline = 0.6pt + ink

#let scene-break() = line(length: 100%, stroke: 0.4pt + muted)

#let prop(info, key) = info.props.at(key, default: "").trim()

// A section whose body is nothing but plain lists: skills, set as a compact run of lines.
#let only-lists(body) = {
  if body.func() == list { return true }
  if not body.has("children") { return false }
  let skipped = (metadata, parbreak, [ ].func())
  let parts = body.children.filter(p => p.func() not in skipped)
  parts.len() > 0 and parts.all(p => p.func() == list or (p.has("children") and only-lists(p)))
}

#let section(info, body) = {
  let it = heading(level: info.level, numbering: none, info.title)
  let titled = if info.anchor == "" { it } else [#it#label(info.anchor)]
  if info.level == 1 {
    titled
    if only-lists(body) {
      set list(marker: none, indent: 0pt, body-indent: 0pt, spacing: 0.6em)
      body
    } else {
      body
    }
    return
  }
  if info.level > 2 {
    titled
    body
    return
  }
  // An entry: kept with the first lines of what was done.
  let dates = prop(info, "DATES")
  let place = (prop(info, "ORG"), prop(info, "LOCATION")).filter(p => p != "")
  block(width: 100%, above: 1em, below: 0.5em, breakable: false, sticky: true, {
    set block(spacing: 0.35em)
    grid(
      columns: (1fr, auto),
      column-gutter: 1em,
      titled,
      align(right, text(fill: muted, dates)),
    )
    if place.len() > 0 { block(text(style: "italic", place.join(" · "))) }
  })
  body
}

#let header-block(doc) = {
  let contact = ()
  for key in ("EMAIL", "PHONE", "ADDRESS", "WEBSITE", "LINKEDIN") {
    contact += doc.meta.at(key, default: ()).filter(v => v != "")
  }
  if doc.title == "" and contact.len() == 0 { return }
  block(width: 100%, below: 1.4em, {
    set align(center)
    set par(justify: false, leading: 0.45em, spacing: 0.8em)
    if doc.title != "" { par(text(size: 24pt, tracking: 0.04em, doc.title)) }
    let subtitle = doc.meta.at("SUBTITLE", default: ()).join(" ")
    if subtitle != none and subtitle != "" { par(text(size: 11.5pt, style: "italic", fill: muted, subtitle)) }
    // Each part of the contact line stays whole.
    if contact.len() > 0 { par(text(size: 9.5pt, contact.map(c => box[#c]).join([#h(0.5em)·#h(0.5em) ]))) }
  })
}

#let template(doc, body) = {
  set page(width: 612pt, height: 792pt, margin: 54pt)
  // A line box of 1em, so that the leading gives a line pitch of 1.3em.
  set text(font: "EB Garamond", size: 10.5pt, fill: ink, top-edge: 0.7em, bottom-edge: -0.3em)
  set par(justify: false, leading: 0.3em, spacing: 0.6em)

  show heading: set text(size: 10.5pt, weight: "bold")
  show heading: set block(above: 0pt, below: 0pt)
  show heading.where(level: 1): it => block(
    width: 100%,
    above: 1.5em,
    below: 0.8em,
    sticky: true,
    inset: (bottom: 3pt),
    stroke: (bottom: hairline),
    text(size: 11pt, tracking: 0.08em, smallcaps(all: true, it.body)),
  )
  // A level-3 heading, within an entry.
  show heading.where(level: 3): set block(above: 0.8em, below: 0.4em, sticky: true)

  set list(indent: 0.2em, body-indent: 0.6em, spacing: 0.45em, marker: ([•], [–]))
  set enum(indent: 0.2em, body-indent: 0.6em, spacing: 0.45em)
  set terms(hanging-indent: 1.4em)
  show link: set text(fill: ink)
  show raw: set text(font: "IBM Plex Mono", size: 1.05em)
  set table(inset: (x: 6pt, y: 3pt), align: left, stroke: (x, y) => (top: 0.4pt + muted))

  header-block(doc)
  body
}
