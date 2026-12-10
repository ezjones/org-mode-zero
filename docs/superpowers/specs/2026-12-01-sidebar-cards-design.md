# Sidebar cards (library + sheet cards) — short design

Approved by the user 2026-12-01 ("do it but make sure we have the nice rounded corners for cards etc").

## Intent

A second way to browse files, after Ulysses: a library column of places and folders, and beside it a column of
cards. Each card shows a file's title in bold, a few lines of what is already in it, and its tags. The user
browses by what is in a file, not only by its name.

## Approaches

- **One column:** folders become group headers and files become cards under them. This fits the current sidebar.
- **Two columns, like Ulysses (picked by the user):** library on the left, the selected place's cards beside it.
- Reading excerpts lazily from disk (rejected): it adds disk reads per scroll, and cards would show up late. The
  excerpt goes into the index instead.

## The design

- **Toggle:** an icon in the sidebar header switches between the tree (today's sidebar, unchanged) and the
  library + cards. The choice is a setting (`sidebar_view`: `tree` | `cards`), saved through `AppData::write`.
- **Library column:**
  - "All" and "Last 7 days" (by file mtime) at the top.
  - Then the folder tree with folders only. Folder icons and colours are kept, and folders open and close as
    the tree's do.
  - The selected place is highlighted.
- **Cards column:**
  - **Which files:** those in the selected place. A folder shows its own files only, not its subfolders'.
  - **Order:** newest modified first.
  - **Card content:**
    - Title in bold: `#+TITLE`, else the file name without `.org`.
    - Then up to 3 lines of excerpt, ellipsised.
    - Then `#+FILETAGS` as chips.
  - **Clicks:** a click opens the file in the focused pane (as a sidebar file row does), and the open file's
    card is highlighted.
  - The column header shows the place's name.
- **Look, rounded throughout:**
  - Cards have 10 px corners, with an 8 px gap between cards and 12 px padding inside.
  - Selected and hovered cards fill with a rounded tint, never a full-width band.
  - Tag chips are pills (`rounded_full`).
  - Library rows highlight as 6 px rounded pills.
  - Colours come from the theme palette only, in all themes.
- **Filter:** the sidebar filter box filters cards by title, excerpt and tags.
- **Layout:** both columns can be resized, and their widths are saved as settings. Hiding the sidebar or zen
  mode hides both columns.
- **Excerpt (org-index):** `FileEntry.excerpt: String`, at most 240 chars, built at index time from the source
  text:
  - **Leave out:** `#+` keyword lines, drawers (`:PROPERTIES:`…`:END:` and others), planning lines, comment
    lines, block delimiter lines and table rules.
  - **Keep:** heading text, without stars, TODO keyword, priority and tags.
  - **Join:** whitespace runs become single spaces, and the excerpt is cut at a char boundary.
  - **Cache:** the format version is bumped, so old caches rebuild.
- **Big folders:** the cards column draws only the visible cards (a uniform list). Nothing reads a file to
  draw a card.

## Not in v1

- Dragging a card onto a folder to move the file.
- Ordering cards by hand.
- A trash place.
- Showing headings in card mode.

## Left to the builder

The icon glyphs, the exact excerpt line height, and the default column widths (suggest 200 px library, 280 px
cards).
