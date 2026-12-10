# Review: #268, plan 10 Task 1 (en-editor `Buffer`, `Change`, per-origin undo grouping)

Commit 646c5a3 (diff main..646c5a3), branch `loop/plan10-panes`. Read against plan 10 Global Constraints,
en-editor Shared interfaces, Task 1, and CLAUDE.md. Quick gate passed on 646c5a3 (whole workspace); not re-run.

Bar: blocking = breaks behaviour, tests, or the plan's safety boundary (a user's text lost or wrongly written).

## Verdict: APPROVE

No blocking findings. `OrgEditor` is behaviourally unchanged: its one `record` call passes its own entity id, which
is constant for the editor's own stack, so the new `top.origin == origin` test is always true there; the
can_undo/can_redo/clear_undo/state_id delegations are line-for-line the old bodies. `Buffer::edit` reproduces
`OrgEditor::apply`'s text path (inverse against the pre-edit text, `doc.edit`, `lines.apply`, version bump,
record unless Undo/Redo). No file I/O, no new writer, org-core untouched, tests in `tests/it/` as CLAUDE.md requires
(the plan's `tests/buffer.rs` path is overridden by that rule, correctly).

## Implementer's deviations, judged

1. **Insert at offset 5, not 6.** Accepted. The plan is self-inconsistent: inserting at 6 in `* A\nbody\n` gives
   `boxdy`; the plan's expected text `bxody` is offset 5. Matching the stated text is the right call.
2. **`Change.lines == LinesChange { old: 0..2, new_len: 2 }`, not "line 1 only".** Accepted. `Lines::apply`
   re-classifies the re-scanned unit (the heading's section, both lines); asserting the real value pins it and is
   still bounded (the section, not the file). Plan wording was loose.
3. **"Heads unchanged" checked as `heads.len() == new_heads` plus one level-1 headline after.** Accepted as minor:
   it is the observable shape `heads_changed` (Task 3a) will be computed from. A stricter check (headline list
   before == after, levels and `line_start` shifted) would be better but is not required here.
4. **`Buffer::edit` does not check `read_only`.** Accepted for Task 1 (the interface returns `Change`, no refusal
   channel; `OrgEditor::apply` still refuses; `save` refuses lossy). See minor 8 for Task 3a.
5. **`swap(_, false)` closes the open group; any `swap` clears `last_change`.** Accepted. `OrgEditor::set_defaults`
   does not close the group today, so this is a tiny grouping difference (a defaults change mid-word starts a new
   group), harmless and arguably right. Clearing `last_change` is fine: a swap rebuilds rows anyway.
6. **`set_last_after` is a no-op after an Undo/Redo edit.** Accepted, and important: after an undo the stack top is a
   different entry than the one just applied; correcting its `after` would corrupt that entry's caret. Correct.
7. **`UndoStack`, `Entry`, `Buffer` derive Clone/PartialEq/Eq.** Accepted; CLAUDE.md asks public types to derive
   these. (`Buffer: Clone` would let someone make a second history of one file; no caller does, and Task 3a holds it
   in an `Entity`.)
8. **Known gaps (no defaults setter; `edit` has no `moved`).** Accepted for Task 1; tracked to #270/#272. See minor 2.

## Findings (all minor, ledgered)

1. **`map_view_point` checked by hand, correct.** Filtering out zero-width inserts at `p` before `map_offset` keeps
   the point before them; a replacement starting at `p` keeps `p` at `from`; a deletion ending at `p` followed by an
   insert at `p` maps to the deletion's start. Multiple inserts at `p` are all filtered. No issue; noted for the record.
2. **`swap(doc, false)` cannot carry new defaults.** The plan calls it "a re-parse with new defaults", but
   `Buffer.defaults` has no setter, so after a defaults re-parse the next `edit` re-scans with the old defaults (wrong
   TODO keywords etc. in the re-scanned section). No caller in Task 1. Fix in the task that moves `set_defaults` onto
   the buffer (#270/#272): either `swap(doc, Some(defaults))`/a `set_defaults`, not two calls that can drift.
3. **`swap(doc, false)` trusts that `doc.text == self.text()`.** Undo inverses are byte splices against the current
   text; a caller passing a different text with `clear_undo == false` would make a later undo write wrong bytes (the
   safety boundary). No caller yet. Suggest `debug_assert_eq!(doc.text, self.doc.text)` in the `false` branch when
   the task that first calls it lands.
4. **Handoff for Task 3a (not a defect here): buffer-side undo must close the open group.** In Task 1 `Buffer` has no
   undo/redo step; `edit(Undo|Redo)` only applies splices and never touches the stacks, so nothing can go wrong yet.
   `OrgEditor::step` closes the group before applying; whichever task adds the buffer's step must do the same (in the
   step, or in `edit` for those kinds), or a word typed right after an undo can merge into the entry below the undone
   one. Grouping only, not bytes (merge checks contiguity).
5. **Recorded splices are now sorted.** `Buffer::edit` sorts before recording; `OrgEditor` recorded them unsorted.
   Checked: `apply_splices`, `map_offset` and `Document::edit` all use the same stable `sort_by_key((from, to))`, as
   does `Buffer::edit`, so redo applies them in the same order as the original edit. Identical result.
6. **Per-keystroke cost.** `edit` clones the splice list twice (undo record and `last_change`); for typing that is
   one tiny string each, for a big paste one extra copy of the paste. Within the plan's bounds.
7. **Plan text.** The plan's Task 1 bullet should be corrected: "insert `x` at 6" to 5, and "covers line 1 only" to
   the section wording, so Task 3a's reader does not expect single-line `LinesChange`s.
8. **`read_only` in `Buffer::edit`.** Once views delegate to the buffer (Task 3a), the buffer is the place every path
   meets; a `debug_assert!(!self.read_only)` there would catch a future caller that skips the view's check.
