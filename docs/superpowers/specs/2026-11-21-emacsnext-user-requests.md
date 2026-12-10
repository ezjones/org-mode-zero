# User requests, 2026-11-21 (session capture)

Everything the user asked for in the 2026-11-21 afternoon session, in their words where it matters. This file feeds
the plans written next (plans 6-9 below). Nothing here is approved as a design yet: each item becomes a spec section
or a plan the user approves before a loop builds it.

## Where things stand (14:45)

- Shine theme (#147): user passed the Windows check (orange accent, sidebar tooltip). Merged to main (bbb0fe0),
  pushed. Issue closed.
- Plan 4 (editing, #76-#107): main merged into `loop/plan4-editing` (b817956, quick gate passed). The user's "I can't
  scroll in Settings" was checked on the theme build, which does not contain plan 4's #119 fix; the re-check of #119
  and #114 needs the plan-4 build, run on the scratch root `\\wsl.localhost\<distro>\home\<user>\emacsnext-scratch\check`
  (plan 4 saves files: never `~/org`). The user asked what #114 is: `C-c C-t` changed the TODO state and also typed a
  stray `t` into the file.
- Plan 5 (outline commands, links, sidebar drag, #123-#146): user said "use the tyson loop". It needs plan 4's code,
  so it runs stacked on `loop/plan4-editing` until plan 4 lands.

## 1. Org parity basics (user: "keep adding all the basic functionality so we have more parity with org")

User picked all four (14:41):
- **Lists and dates:** new list item continues the list; `C-c C-c` ticks a checkbox and updates `[n/m]` / `[n%]`
  cookies up the tree; `C-c .` inserts a timestamp; `C-c C-s` / `C-c C-d` schedule and set a deadline;
  Shift-arrows change dates (day under the caret, repeaters kept) and priorities.
- **Agenda:** day/week agenda and a list of every TODO across the org folder, from the existing index; jump to the
  heading.
- **Capture:** `C-c c` capture templates; a note or TODO filed into a chosen file/heading without leaving the current
  place. High-risk: writes user files.
- **Tables:** Tab realigns and moves between cells; insert/delete rows and columns (Org's table editor).

Behaviour reference: the user's Emacs config (capture templates, agenda files, keys) and
`reference/` (Org syntax). Emacs-checked goldens as in plans 4-5.

## 2. Motion: "fancy animations to differentiate and surpass what Emacs can do"

User, 14:42: "when showing minibuffer items or capture windows it should have an animation or effects that emacs
can't do"; "checking boxes, maybe expanding and collapsing inline text is animated too and so on"; "capture panels
show up animated".

Prototype (local, gitignored): `.superpowers/mockups/reading/motion.html`: minibuffer (panel drops in, rows cascade,
selection glides, chosen row flashes), capture (rises with a spring, files by flying into the sidebar target, which
pulses and shows a count badge), fold/unfold (height grows, lines fade in staggered, chevron rotates), TODO to DONE
(keycap press, colour crossfade, strike sweep, CLOSED line slides open, small burst).

Surfaces to animate (at least): minibuffer / M-x / completion lists, search overlay, capture panel, fold/unfold and
cycling, narrowing, checkbox toggle, TODO cycle, inline expand/collapse of hidden text (links, emphasis markers,
drawers, blocks), refile/move (heading slides to its new place), sidebar drag, agenda view changes, tab open/close,
toasts/bars (conflict bar, lock banner).
Rules: one set of motion tokens (durations, curves); only what gpui can animate (opacity, position, size, colour,
shadow, icon rotation); viewport-only work (big files stay fast); a reduce-motion setting (and the OS setting) turns it
off; no animation ever delays a keystroke's effect on the text.

## 3. Rich views of Org: cards and kanban (user: "similar to what Obsidian does but all in Org and better visually")

User, 14:42-14:43: "a fancy way to show org elements like properties as cards or kanban".
- Properties drawers shown as cards (not raw `:PROPERTIES:` lines), editable in place.
- Kanban board: headings as cards in columns by TODO state (or by a property / tag); dragging a card between
  columns changes the TODO keyword (an Org edit, logged like `C-c C-t`), within a file or across a query.
- Obsidian-Bases-like views over the index: a query (tags, properties, TODO, dates) shown as a table, cards or
  board, saved in Org itself (e.g. a `#+begin_view` block or a heading property), all data staying plain Org.
- Visually better than Obsidian: uses the Shine / reading-view design language and the motion layer.
High-risk where a view edits files (drag between columns, in-place property edits).

## 4. Reading view (#148)

Mockup with two looks (Shine, Tufte; `.superpowers/mockups/reading/index.html`, `sample.org`). User: "not sure yet, I
want to try both." Waits on the user's pick; then spec and plan. Known cost: chips/keycaps need custom inline layout
in gpui. Tufte look uses ET Book (MIT) and tufte.css values from rstudio.github.io/tufte.

## Plan numbering (proposed)

- Plan 6: Org editing basics: lists and checkboxes, dates and priorities, tables (in-file edits).
- Plan 7: Agenda and capture (cross-file; capture is high-risk).
- Plan 8: Motion layer (tokens, the surfaces above, reduce-motion).
- Plan 9: Rich views: property cards, kanban, saved query views.
- Export (roadmap's old plan 6) moves after these; reading view follows #148's pick.

## 5. Beyond Emacs (user, 2026-11-21 22:54-22:59: "something emacs cannot do because of bad rendering")

- **Panes with Emacs keys** (user: "pane splitting too with C-x-3 etc the emacs defaults but with our panes"). Chose A:
  the same file can show in two panes, one shared text and undo, each pane with its own caret, scroll and folds (Emacs
  behaviour; reworks plan 4's one-editor-owns-the-file, so its own plan and a high-risk review). Keys C-x 2/3/0/1/o,
  C-x 4 family. Picked extras (idea 8): animated split and resize, inactive panes dim, drag a heading from one pane to
  another to refile, an outline pane that follows the caret, a live agenda pane.
- **Link hover previews** (idea 6): hovering an `id:` / `file::*Heading` link shows a live card of the target.
- **Writing stats sidebar** like Ulysses / iA Writer: word count with a goal ring ("3,180 words of at least 5,000"),
  stats for the file / heading / selection.
- **Coloured icons** for sidebar folders and files, Ulysses style (a coloured glyph per group).
- **Export previewer with themes** before exporting (Ulysses: manuscript, academic, blog looks side by side); builds on
  the roadmap's export plan.
- Not picked now: proportional-font tables, perf overlay, smooth image scrolling, sticky heading path, transclusion,
  minimap.
