# Design System — Org Mode Zero ("Org mode without Emacs")

## Visual World

**Cartographic Survey Atlas** (seed reference `seed:543a595ced38159d`): treats plain-text `.org` outlines and desktop tooling like a finely printed survey monograph. Real application screenshots are mounted like exhibition inset plates with hairline corner registration ticks over cool mineral vellum, paired with zero-drift tabular specifications and a dense technical colophon.

## Palette

- **Ground (`--ground`):** `#eef1ee` — mineral survey vellum
- **Tinted band (`--ground-band`):** `#e5eae6` — subtle tonal section divider
- **Plate paper (`--paper` / `--paper-pure`):** `#f8faf8` / `#ffffff` — screenshot mounts and tables
- **Primary ink (`--ink`):** `#162028` — deep navy-slate
- **Secondary / muted ink (`--ink-secondary` / `--ink-muted`):** `#43535f` / `#5a6a76` — hue-tinted slate (≥ 5.5:1 on `#eef1ee`)
- **Primary action (`--vermilion` / `--vermilion-hover`):** `#c0482b` / `#a73a20` — reserved strictly for primary download CTAs and brand center datum
- **Active state / data (`--steel`):** `#255373` — active view tabs, tabular timings, links, focus rings

## Typography

- **Display:** `Schibsted Grotesk` (600–700, `-0.036em` hero tracking, `text-wrap: balance`), falling back seamlessly to self-hosted `Geist`.
- **Body & UI:** Self-hosted `Geist` (SIL OFL 1.1, matching Org Mode Zero's bundled chrome font).
- **Code, Shortcuts & Timings:** Self-hosted `Geist Mono` (SIL OFL 1.1) with `font-variant-numeric: tabular-nums`.

## Component & Surface Rules

- No eyebrows/kickers above headings, no gradient text, no neon glows, no uniform icon-card grids.
- Real screenshots captured directly from the native GPUI binary (`website/screenshots/`) carry the visual proof, framed with hairline corner registration ticks and full-resolution lightbox inspection.
- Browser surfaces (`::selection`, scrollbars, `text-underline-offset`, focus rings) are themed directly from the palette.
