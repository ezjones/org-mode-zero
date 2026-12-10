# Review: #269, plan 10 Task 2a (d75563b, range 24989a9..d75563b)

**Verdict: APPROVE**

Scope: `OrgEditor`'s file accessors gain `cx: &App`, call sites updated, no behaviour change, no field moved,
no new tests. I did not rebuild or rerun tests; the quick gate passed on d75563b.

## How it was checked

- Token-level word diff (`--word-diff-regex='[A-Za-z0-9_]+|[^[:space:]]'`) over all 87 files. The only token
  changes are `+cx` (468), `-_` (161, closure params `|e, _|` becoming `|e, cx|`), plus the internal edits
  listed below (`doc.`, `.as_str`, `'a`, `<'a>`, `_cx: &App`, `pub(crate)`, `undo.`, `cloned`→`clone`).
  No assertion, test name, literal or control flow changed anywhere: no test was weakened or removed
  (347 insertions, 347 deletions).
- Every hunk that differs by more than `cx` was read by hand (36 hunks, all in `crates/en-editor/src`).
- All ten accessors the plan names have `cx: &App` (`_cx`, unused): `document`, `text`, `version`, `path`,
  `read_only`, `defaults` (editor.rs), `is_dirty`, `state_id`, `can_undo`, `can_redo` (undo.rs). They still read
  the editor's own fields. No field moved (`Buffer` is still unused by `OrgEditor`).
- `en-app` is the only dependent of `en-editor`, so no other crate needed a call site change.

## Findings

No blocking findings.

1. (minor) The lifetime shape differs from Shared interfaces: `document<'a>(&'a self, _cx: &'a App) -> &'a Document`
   (also `text`, `path`, `defaults`) where the plan has `(&self, cx: &'a App)`. It has to be this way while the
   field is still on the editor. Task 2b's form ties the result to `cx` only, which is looser for callers, so
   2b should not break any of the call sites migrated here.
2. (minor) Inside en-editor, where a helper has no `cx`, the call was not threaded through: it became a direct
   field read instead. All are equivalent today (`self.text()` == `&self.doc.text`, `self.document().newline()` ==
   `self.doc.newline()`, `self.version()` == `self.version`, `self.path().cloned()` == `self.path.clone()`,
   `self.state_id()` == `self.undo.state_id()`). Note for 2b: each one becomes a compile error when the field
   moves, so the compiler still finds them. Sites: find.rs 147-148; ime.rs 21, 46, 52, 67, 86; input.rs 51, 71,
   89, 107, 122, 131, 157, 187; kill.rs 69, 107, 116, 157, 179, 199; select.rs 89, 97, 106, 127; editor.rs 1758,
   1813, 1915; context.rs 13, 18; undo.rs 232. Some of these sit in helpers with no `cx` today
   (`marked_utf16`, `word_start`/`word_end`, `point_line`-style helpers in ime/select/kill). 2b has to add `cx` to
   them, which matches 2b's "helpers that read the text take `cx`".
3. (minor) `OrgEditor.version` became `pub(crate)` so `context.rs` (a sibling module) can read the field
   directly. This is temporary and goes away when 2b moves the field into `Buffer`.
4. (minor, 2b note) Two `pub` editor methods en-app calls without `cx` are `selection()` (capture.rs 487,
   workspace.rs 1270) and `composing()` (saving.rs 110). Neither reads the text today (`mark`/`point`, `marked`),
   so 2b's "en-app is untouched" holds only if they stay view-local. If 2b makes either read the buffer, en-app
   call sites change too.
