# Review: #270, Plan 10 Task 2b — `OrgEditor` reads and writes through its `Buffer`

Range `ad5926d..a94785a` (commits `ef6026b` test, `2641f8b` editor, `a94785a` app call sites; `3c8aa8d` is the
architect-ruled amendment). The earlier `6b6fc6d`/`6d7b354` wip and its revert `da9f400` cancel out
(`git diff 6b6fc6d^ da9f400` is empty). Bar: blocking = breaks behaviour, tests, or the undo/save/dirty safety boundary.

## Verdict: APPROVE

No blocking findings. The move is mechanical. Undo record order, dirty state, the saved id and version bumps come
out the same as before for a single view.

## What was checked

1. **Undo record order (`apply`, `editor.rs:589-624`).** Before: `was_open` was read before the edit, `place` closed
   the group, `set_open(was_open)` ran, then `record(.., after = clamped p, ..)`. After: `Buffer::edit` records with
   the group state from before the edit (the same `was_open`, since nothing runs between the two) and the raw
   caret. `open` is read after recording, `place` closes the group, then `set_group_open(open)` and
   `set_last_after(p)` run. `record`'s merge test (`origin`, `kind`, `before == top.after`) does not depend on the
   new `after`, and `top.after` was already corrected to the clamped caret by the previous `set_last_after`. So
   the merge decision, the open flag left behind and the stored `after` all match the old ones. `place` touches
   no undo state apart from `close`, which is then overwritten. Undo/Redo kinds record nothing, and
   `set_last_after` does nothing for them (`recorded == false`), as before. `step` still closes the group, peeks,
   applies (no record), then `commit_step`. Between peek and commit no entry can be pushed, so `commit`'s
   `pop` takes the peeked entry. `apply_arrival`'s `set_note` still lands on the entry `apply` just pushed.
   `editor_undo_is_the_buffers` pins "two typed chars = one group, undo leaves it clean".
2. **`Buffer::set_defaults` / `swap`.** `set_defaults` re-parses `doc.text.clone()` with the new defaults, so the
   `debug_assert_eq!` in `swap(.., false)` always holds. Task 1's `swap_reload_clears_history` also passes
   same-text docs. `swap(false)` closes the group, which the old `set_defaults` did not do directly. Its `place`
   closes it anyway, so nothing changes. History, saved id and dirty state are kept. The version bumps once, as
   the old `self.version += 1` did, before `place`, so `note_reveal_fx` and `ctx_cache` see the same thing. At `ad5926d`, the editor bumped the version in
   exactly three places (`editor.rs:545/600/700`: `set_defaults`, `apply`, `replace_document`). They map one for
   one to `swap`/`edit`, so `todo_command`'s repeat test (`version - 1`), the yank check in `kill.rs` and the fx
   retention see the same counts.
   `replace_document` → `swap(doc, true)` does the old `clear_undo(); saved = 0; doc = ..; version += 1` in the
   same order relative to `place`. The capture constructor now passes its defaults through
   `with_defaults → Buffer::new`, where before it overwrote `e.defaults` after `new`. Neither re-parses, so the
   result is the same.
3. **Call-site word diff.** The en-app src (`workspace.rs` `narrowed_title(cx)`), the en-app tests
   (`heading_style`, `heading_style_write`) and the en-editor tests (`bullets`, `heading_mark`, `motion`) gain only
   `cx` arguments and `|e, _|` → `|e, cx|`. No assertion or logic token changed. The other en-editor src files
   (`context`, `date_cmds`, `find`, `ime`, `input`, `kill`, `list_cmds`, `outline`, `select`, `table_cmds`) only
   swap `self.doc`/`&self.lines`/`self.version`/`self.read_only` for the `cx` accessors, add `cx` parameters and
   swap `self.undo.*` for the `Buffer` helpers.
4. **Fields.** `OrgEditor` has no `doc`, `lines`, `defaults`, `version`, `undo`, `read_only` or `path` field left
   (only `reveal_version`, `last_todo` and `ctx_cache`, which are view-side caches keyed on the buffer's version).
   `origin` is still `cx.entity_id().as_u64()`. `Edited { version }` carries `ch.version`, the same value as
   before.

## Minors (ledger; none blocking)

1. **Undo entries now store sorted splices.** `Buffer::edit` sorts splices before recording; the old code stored
   them in the op's order (the inverse was always sorted). Apply sorts anyway, so undo and redo bytes are the
   same. The one place order matters is `step`'s arrival text, `e.splices.iter().map(insert).collect()`, and
   `insert_subtree` always emits exactly one splice. Not a change today. Worth a comment if an arrival ever
   carries more than one splice.
2. **`OrgEditor::clear_undo(cx)` has no caller** in the workspace (the reload goes through `swap(.., true)`). The
   amendment names its signature, so it stays. It could go in 3b when `reload_document` replaces
   `replace_document`.
3. **`Buffer::clear_history` keeps `saved`**, which differs from `swap(.., true)` (saved = 0). This matches the old
   `clear_undo` (which also left `saved` alone), and it has no caller (minor 2). Noted so 3b does not pick it for a
   reload.
4. **The new `window` harness in `tests/it/buffer.rs`** repeats the theme and window setup that about ten sibling
   modules each carry. This follows the existing per-module convention, so it is a candidate for a shared
   `tests/it/common` helper later, not now.
