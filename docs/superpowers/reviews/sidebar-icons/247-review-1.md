# Review: sidebar-icons Task 1 (#247), `update_file_properties`

Branch `loop/sidebar-icons`, commits `main..ae9c4d5` (48e80b1, cb06681, 120e1f6, ae9c4d5).
Scope: `crates/org-core/src/ops/file_property.rs`, `crates/org-core/tests/file_property.rs`,
`crates/org-core/tests/golden/property/`, `tools/org-golden-property.{sh,el}`, `.gitattributes`, `ops/mod.rs`.
Bar: blocking = breaks behaviour, tests, or the plan's safety boundary (only the drawer changes; no data loss).

## Verdict: CHANGES REQUIRED

One blocking finding (1). The safety boundary holds: I found no byte outside the drawer lines changed, no panic and no
BOM or CRLF damage.

## What I checked

- `cargo test -p org-core --test file_property`: 11 passed. The gate log `.superpowers/gate/20261122-061729` (after
  HEAD's commit) shows build, test and fs-write grep all passing.
- I ran 16 extra cases through `tools/org-golden-property.el` on Emacs 30.2 / Org 9.7.11, in `/tmp` and not
  committed. They were duplicate keys, `KEY+` with delete, an indented drawer, an empty drawer, comment-only files, a
  comment with no final newline, a blank first line, a comment/blank/comment start, an unclosed drawer, delete-all
  then set, and a drawer at EOF with no newline. Ours matches Emacs on 10 of them. The rest are finding 1 (4 cases),
  minor 1 (indentation) and the delete-all-then-set case. In that case Emacs wrote onto the heading because point-min
  was `* H`, and ours is the sensible result.
- I ran 200,000 random preambles through a throwaway probe crate in `/tmp`. Inputs mixed BOM, CRLF, missing final
  newlines, comments, blank lines, `#+TITLE`, headings on line 1, unclosed and stray drawers, duplicate/`KEY+` lines,
  non-ASCII keys and values, and 1-4 changes per call. Results:
  - no panics and no overlapping splices;
  - with a drawer, every splice lies inside `file_properties.range`; with none, there is one zero-width insert;
  - the BOM is always kept, and CRLF files get only CRLF;
  - `Document::edit(splices)` equals `Document::parse(after)` in every case;
  - the re-parse sees the last value set per key, except in the cases of finding 1 and minor 2.
- The deviations the implementer reported are all fine:
  - (a) Putting a new drawer after the leading `# ` comments follows the `set_comment_first` golden.
    `parse_file_drawer` skips the same lines, so the re-parse finds the drawer.
  - (b) `set_blank_lines_then_drawer` is listed in `KNOWN_DIFFS` with a comment. See minor 6.
  - (c) Taking the key spelling as given matches Emacs (`set_replace_lowercase_key`).

## Findings

1. **[blocking] A removal leaves the key readable when the drawer has a duplicate `KEY` or a `KEY+` line.**
   `update_file_properties` deletes only the first matching slot (`(Some(i), None) => slots[i].deleted = true`). After
   that, `Document::property(None, key)` still returns the duplicate's value, or the `KEY+` value through
   `drawer_lookup`'s fallback. This breaks the plan's contract ("The result always re-parses with
   `outline.file_properties` holding the new values"). It also differs from what Emacs does. The plan says
   "`KEY+` lines and duplicate keys follow whatever the goldens show", and Org 9.7.11 deletes every `KEY` and `KEY+`
   line:

   | input | `delete ICON`, ours | Emacs |
   |---|---|---|
   | `:PROPERTIES:\n:ICON: a\n:ICON+: b\n:END:\n* H\n` | keeps `:ICON+: b`, so ICON reads `b` | `* H\n` |
   | `:PROPERTIES:\n:ID: z\n:ICON: a\n:ICON+: b\n:END:\n* H\n` | keeps `:ICON+: b` | `:PROPERTIES:\n:ID: z\n:END:\n* H\n` |
   | `:PROPERTIES:\n:ICON: a\n:ID: z\n:ICON: b\n:END:\n* H\n` | keeps `:ICON: b` | `:PROPERTIES:\n:ID: z\n:END:\n* H\n` |
   | `:PROPERTIES:\n:ICON: a\n:ICON: b\n:END:\n* H\n` | keeps `:ICON: b` | `* H\n` |
   | `:PROPERTIES:\n:ICON+: b\n:END:\n* H\n` | no-op (no slot matches), ICON reads `b` | `* H\n` |

   In Task 3, clearing a file's icon would leave an icon (or a stale value) in place.
   **Fix:** a removal marks every live slot whose key equals `key` or `key+` (ASCII case-insensitive) as deleted. The
   existing `live == 0` path then removes the whole drawer. Add the four inputs above as goldens (`delete_plus_line`,
   `delete_plus_line_keeps_id`, `delete_duplicate`, `delete_duplicate_only`, `delete_plus_only`), generated with
   `tools/org-golden-property.sh`. Then `reparse_sees_values` covers them too.

## Minors (ledger; none blocking)

1. **Indentation.** In an indented drawer (`  :PROPERTIES:` / `   :ICON: a`), a replaced line starts at column 0,
   while Emacs keeps the indentation (`  :ICON:     c`). The change stays inside the drawer line.
2. **Removing the whole drawer can expose a second one.** When a second `:PROPERTIES:` drawer directly follows the
   file drawer, removing the file drawer makes the second one the file drawer, and its values become visible (e.g.
   `ICON+` from it). Emacs deletes the same region, so this is very rare and acceptable.
3. **`remove_file_property` trips the fs-write grep.** The name matches the grep's `remove_file` pattern, so the
   definition in `org-core/src` and every caller carry `// gate: allowed`, including Task 3's production call sites.
   That dilutes a marker meant for test writes into a tempdir. The coordinator could rename it (e.g.
   `delete_file_property`; the plan named it) or tighten the regex to `remove_file\(`.
4. **Same-value check with `KEY+`.** The no-op check compares against the joined `KEY`+`KEY+` value. Setting
   `ICON "a b"` on `:ICON: a` / `:ICON+: b` is a no-op, where Emacs would rewrite the line.
5. **`reparse_sees_values` skips `set_plus_line` entirely.** It could assert the joined value `scroll b` instead.
   That case also means that after a set over a `KEY+` line, Task 2 reads `scroll b`, which is unknown, so the row
   gets the default look. This follows the golden, as the plan says.
6. **Known diff (b) is a product call.** By the plan's rule it goes to the user. Ours edits the drawer after the
   blank lines in place, which matches what our own reader (`parse_file_drawer`) treats as the file drawer. Emacs
   would add a second drawer on top.
7. **Stale doc comment.** `Slot::orig` says "(key, value, `line` range)" but holds only the line range.
8. **Non-ASCII keys** are matched with ASCII-only case folding (`eq_ignore_ascii_case`), so the key `Ünï` will not
   match `üNï`. This is irrelevant for `ICON`/`COLOR`.

## Fix check (d71c58b, c16bc2d): finding 1 FIXED, APPROVED

- **The fix.** A removal now marks every live slot whose key is `KEY` or `KEY+` (ASCII case-insensitive) as deleted,
  through `is_key_or_plus`. When no line is left, the existing `live == 0` path removes the whole drawer. The set path
  is unchanged: it still matches the exact key, so `set_plus_line` still matches Emacs.
- **The goldens.** There are five new ones: `delete_plus_line`, `delete_plus_line_keeps_id`, `delete_duplicate`,
  `delete_duplicate_only` and `delete_plus_only`. Their `.after.org` bytes are the same as the outputs I got from
  Emacs 30.2 / Org 9.7.11 for those inputs in the review run. `property_goldens_match_emacs` passes with
  `KNOWN_DIFFS` unchanged. `reparse_sees_values` covers all five (it skips only `set_plus_line`), and each reparses
  to `ICON = None`.
- **Regressions.** None found. `cargo test -p org-core` with `-D warnings` passes in full, and the deletions of
  adjacent lines give splices that touch but do not overlap.
- **Ledger.** Minor 7 (the stale doc comment) is fixed too. The other minors stay as they are.
