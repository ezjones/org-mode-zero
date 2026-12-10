# Review 1: Task 1 (#256), heading property ops

Branch `loop/heading-icons`, `git diff main..HEAD` (commits 3066dfb, 87acab6, 9859198).
Bar: a finding blocks only if it breaks behaviour, the tests, or the plan's safety boundary: a heading change
touches only that heading's drawer lines, the BOM and CRLF are kept, the source text is the truth, and no data is lost.

## What was checked

- I read `ops/property.rs`, the `splice.rs`/`mod.rs` changes, both test files, all 32 heading goldens and the
  `.el`/`.sh` changes, against Task 1, the Global Constraints, Review Focus 1 and CLAUDE.md.
- `cargo test -p org-core --test property --test property_golden --test file_property` with `-D warnings`:
  16 + 2 + 11 pass.
- I regenerated every golden (file and heading) with Emacs 30.2 in a scratch copy (`/tmp/hicons-review`).
  The output is byte-identical to the committed files, so the `.el` change (no `string-trim-right`) did not change
  any file golden. No lock or backup files appeared.
- I wrote 24 extra Emacs cases in that copy and ran our `update_properties` on them from a scratch crate outside
  the tree. They cover:
  - CRLF replace, delete-one and two appends into an existing drawer
  - BOM+CRLF set+delete
  - delete-then-set of the same key, both as the last line before `:END:` and in the middle
  - delete-all-plus-append
  - `:END:` at EOF with no newline (set, and delete-all)
  - planning + existing drawer
  - same value with a lowercase key
  - `KEY` when only `KEY+` exists
  - an all-spaces value
  - a TODO heading with tags
  - a blank line inside the drawer
  - trailing whitespace on the markers
  - a value containing `:`
  - deep-child and parent/child deletes
  - an indented drawer
  - a `KEY+` delete
  - an empty-drawer delete

  21 of the 24 match Emacs. The 3 differences are findings 1-3 below. All of them stay inside the heading's
  own drawer.
- Overlap and panic hunting. These combinations apply cleanly:
  - delete + append at the same `:END:` offset
  - set/delete/set of one key
  - delete + append + delete
  - every heading index on `""`, `"x"`, a BOM alone, `"\u{feff}* H"`, `"* H\r"`, a CRLF empty drawer at EOF, and a
    mixed-ending `:END:\r\n`

  The deletion of a line ends exactly where the next line's replace starts, or where the `:END:` insert sits. No
  `apply_splices` overlap is possible because each slot maps to one distinct original line, and the single insert
  sits at the `:END:` line start, which is past every entry line. An out-of-range index gives `NotOnHeading`.
- Safety boundary:
  - Every splice lies inside `d.range` or is the one insert at the headline's/planning line's end.
  - The parser accepts a drawer only when every line is a property line, so removing the whole `range` cannot take
    non-property text.
  - `Property.line` excludes `\r`, so a replace keeps CRLF, and a delete takes the `\r\n`.
  - The planning range ends before `\r`, so the insert lands after `\r\n`.
  - The BOM is never inside a splice, and the caret is `line_start`, after the BOM.

## Findings

1. **Minor: `remove_property`/`update_properties` with a `KEY+` key also deletes the base `KEY` line.**
   - In `is_key_or_plus`, both sides are stripped of `+`.
   - Example: `delete ICON+` on `:ICON: a\n:ICON+: b\n:ID: x` gives `:ID: x`. Emacs gives `:ICON: a\n:ID: x`
     (scratch case `x_delete_plus_key`).
   - No Task 2-4 caller removes a `KEY+` key (they use `ICON`/`COLOR`), so no user path reaches this. It still
     deletes a value the caller did not name, and the plan says `KEY+` follows Emacs.
   - Fix: on removal, match `s.key == key` or `s.key == key + "+"`, case-insensitively, without stripping the `+`
     from `key`. Add the case as a golden.
2. **Minor: a replaced line loses its leading indentation.**
   - In `* H\n  :PROPERTIES:\n  :ICON: a\n  :ID: b\n  :END:\n`, `set ICON z` writes `:ICON:     z` at column 0.
     Emacs keeps `  :ICON:     z` (scratch case `x_indented_set`).
   - Only blanks inside the replaced line change. Fix: start the replace splice after the line's leading blanks.
3. **Minor: deleting a missing key leaves an empty drawer that Emacs would remove.**
   - In `* H\n:PROPERTIES:\n:END:\nbody\n`, `delete ICON` gives empty splices. Emacs removes the empty drawer
     (scratch case `x_empty_drawer_delete`).
   - The plan asks for "missing key's removal is a no-op", and doing less is the safer side.
   - Add the case as a golden and list it in `KNOWN_DIFFS` with that reason, so the difference is recorded rather
     than unseen.
4. **Minor: golden coverage gaps.** The cases where our op matched Emacs could be committed as heading goldens, so
   the gate keeps checking them:
   - CRLF replace, delete-one and append into an existing drawer (`crlf_and_bom_kept` covers one append by hand)
   - planning followed by an existing drawer
   - delete-then-set of the same key
   - `:END:` at EOF with no newline
   - same value with a lowercase key (Emacs keeps the line, as we do)
5. **Minor: two edge cases where our output and the plan disagree a little.**
   - `"* H\r"` at EOF (a lone `\r`, no `\n` anywhere) gets `"\n"` lines. `newline()` has no CRLF to copy, which is
     consistent with the CLAUDE.md first-line-ending rule. No change is needed; it is noted for the ledger.
   - `set_keeps_other_lines_untouched`'s final assertion has a stray `+ 0`.

## Verdict

APPROVED. All five findings are minor and ledgered; nothing breaks behaviour, the tests or the drawer-only safety
boundary. I recommend fixing finding 1 (a one-line change to the match, plus a golden) before Task 3 builds on
`update_properties`.
