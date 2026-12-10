# Review 1: branch `loop/heading-icons` (Tasks 1-4, #259 acceptance)

Branch `loop/heading-icons`, `git diff main...HEAD` (3066dfb..541d453). Judged against the plan
`docs/superpowers/plans/2026-11-22-emacsnext-heading-icons.md` (Global Constraints, Review Focus 1-5, Tasks 1-4) and
CLAUDE.md. Read-only review: no source edits, no cargo runs (the full gate had already passed).

Bar: a finding blocks only if it breaks behaviour, the tests, or the drawer-only/one-door boundary. Everything else
is a minor, ledgered here.

## What was checked

- **Focus 1 (drawer only).**
  - I re-read `ops/property.rs` (already reviewed in `256-review-1.md`).
  - Every splice lies in the heading's own `PropertyDrawer.range`, or is the one insert after its headline or planning line.
  - The en-app paths call only `update_properties(doc, idx, &style_changes(c))`, on the `idx` that `heading_matching` resolves.
  - `closed_heading_crlf_bom_kept` and the goldens cover CRLF, the BOM and a missing final newline.
- **Focus 2 (hash, basis, one door).**
  - An open file changes only through `OrgEditor::apply(.., EditKind::Op, ..)` in `style_open_heading`. Nothing in that path calls `org_store`.
  - A closed file follows `style_closed` → `plan_style_closed`, in this order:
    1. `pending`
    2. one `org_store::load` on the background
    3. the lossy, lock and guard checks
    4. `heading_matching`
    5. `Basis::Disk { len, mtime }` against `loaded.disk`
    6. `before_door` and the `find_tab` re-check
    7. `org_store::save` with `Expect::File(loaded.disk)`, `lossy: false` and `ignore_lock: false`
  - A refusal refreshes the entry through `entry_after_write`. That is an index update only, and it is guarded against a tab opened since.
  - No new writer, and the gate's grep is unchanged.
- **Focus 3 (right heading).**
  - The resolve is an exact `line_start` plus a full olpath match.
  - `IconPicker::apply` and `set_row_colour` re-take the reference at each click, so the second pick sees the new basis.
  - `same_title_twin_untouched`, `moved_heading_refused` and `closed_heading_two_picks_both_land` are present.
- **Focus 4 (undo, narrowing, shown at once).**
  - There is one `apply` per pick.
  - Undo and redo now call `refresh_from_buffer`, keyed on the new `last_edit_kind`, so the sidebar row follows.
  - The editor bullet reads the live document.
  - Narrowing is subtree-shaped (`fold.rs` `narrow_to_subtree`), so a heading whose `line_start` is inside has its drawer inside too. A zero-width insert at the range end is accepted (the `** C` case of `narrowed_inside_allowed`).
- **Focus 5 (swatch row cannot crash).**
  - Each dot calls `stop_propagation`, then `close_row_menu` and `set_row_colour` in one `ws.update`. It never reads the popup.
  - I read gpui-component 0.9.0's `popup_menu.rs`. A handler-less `ElementItem` that gets Enter (`confirm`) or a click on its padding has no handler and no action, so it only dismisses. `DismissEvent` then reaches `close_row_menu`, which is idempotent through `take()`. There is no unwrap or index on that path, so it is no crash path.
  - `set_row_colour` routes through `set_item_style`, so it uses the same refusals, door and undo.
- **Tests.** Every test the plan names for Review Focus 1-5 is present by name in these four files:
  - `heading_style_write.rs`
  - `menu_swatches.rs`
  - `heading_mark.rs`
  - `heading_style.rs`

## Findings

1. **Minor: open-file heading refs ignore their `Basis::Buffer`.**
   - The problem:
     - `retake_heading` (open branch) and `style_open_heading` resolve `offset + olpath` in the live buffer.
     - They never compare the ref's `Basis::Buffer(v)` with `e.version()`. `move_in_buffer` makes that check (its `fresh` closure).
     - A ref from the sidebar or Embark comes from the index entry. During the idle window before `refresh_from_buffer` lands (plain typing emits no `OutlineChanged`), that entry can be stale.
   - The impact:
     - Usually a stale offset matches no `line_start`, and the pick refuses with "The outline changed".
     - It hits the wrong heading only when a same-olpath twin sits exactly at the stale offset. Example: in `* T\nabc\n* T\n* T\n`, delete `abc\n`, then right-click the second `T` within 2 s, and the third one is styled.
     - The change is to that twin's drawer only, in the buffer, and one undo restores it.
   - It is not blocking because the plan's `retake_heading` interface specifies exactly this resolve.
   - Suggested fix: for refs taken from the index (row menu, swatch dot, Embark), refuse and `refresh_from_buffer` when `r.basis != Basis::Buffer(e.version())`, as the move preflight does.
     - Do not put a plain version check inside `retake_heading`. The picker stores the re-taken ref, then the pick's own `apply` bumps the version, so the second pick of a session would always refuse.
2. **Minor: the closed path resolves before it checks the basis.**
   - The plan orders it basis first, then resolve.
   - When an external edit both changes the disk and shifts the heading, the echo is "The outline changed; nothing was changed" rather than "`<name>` changed on disk; nothing was changed".
   - Both refuse, and both refresh the entry, so only the message differs.
3. **Minor: a fast second closed pick can be falsely refused.**
   - `finish_style` clears `pending` before the async `entry_after_write` lands.
   - A pick in that gap re-takes the old basis, gets "changed on disk; nothing was changed", and refreshes. A retry works.
   - The refusal is on the safe side. `closed_heading_two_picks_both_land` parks between picks, so it does not see this.
4. **Minor: the narrowing check tests only `h.line_start`, not every splice as the plan states.**
   - It is equivalent today, because narrowing is subtree-shaped and a heading's drawer lies inside its own subtree.
   - `narrowed_outside_refused` covers a heading before the narrowed range only. No test covers one after it.
5. **Minor: for an open file, a heading row can lose its menu items until a refresh lands.**
   - This happens when `indexed_version` has no entry for that file, for example just after a re-index and before `refresh_from_buffer` lands.
   - `indexed_heading_ref` then returns `None`. The heading's swatch row silently disappears, and "Icon and Colour…" echoes "The outline changed; nothing was changed".
   - It is self-healing and only a UX issue.
6. **Minor: `top_folder_has_no_swatches` is a unit test of `row_has_swatches`, not the plan's menu-level assertion.**
   - The plan asks that "the root row's menu has no `menu-swatch-*` element".
   - The test's comment says the sidebar has no separate root row, so Decision 7 never applies in the UI. The predicate is right as written.
7. **Minor, carried over from `256-review-1.md` findings 1-4 (still open).**
   - Removing `KEY+` also deletes the base `KEY` line, because `is_key_or_plus` strips `+` from the query.
   - A replaced line loses its leading indentation.
   - An empty-drawer delete keeps the drawer, with no `KNOWN_DIFFS` entry.
   - The golden-coverage additions were not made.
   - No Task 2-4 caller removes a `KEY+` key or writes into an indented drawer from a user path that matters here.
8. **Minor: a heading with only `:ICON+:` is handled oddly.**
   - `drawer_lookup` falls back to `ICON+`, so `current_style_choice` reports that value as the icon.
   - A swatch click then re-sends `ICON` and appends a plain `:ICON:` line beside the `:ICON+:` one.
   - The change stays inside that drawer. This is a contrived input.

## Verdict

APPROVED. Every finding is minor and ledgered.
- The drawer-only boundary holds on every path.
- The one door holds: a closed file reaches disk only through `org_store::save`, with the load's `Expect` and the basis check. An open file only changes its buffer.
- The swatch row has no panic path.

Finding 1 is the one worth a follow-up issue.
