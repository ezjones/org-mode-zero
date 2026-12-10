# Review: #273, Plan 10 Task 4a (views in panes, one save per buffer, closing views)

Range `85b7a64..d64d4af` on `loop/plan10-panes`. Reviewer: Opus, one review (high-risk).

**Verdict: APPROVE**

The bar: a finding blocks only if it breaks behaviour, breaks tests, or loses or wrongly writes user text. No finding in this range does. Everything below is a ledgered minor.

## Findings (all minor)

1. **`checked` still compares editors, not buffers** (`saving.rs:455`). `check_file` remembers `find_tab`'s editor. With two views, `view_for` follows focus. If focus moves between the check and its answer, the answer is dropped, so a clean reload or a conflict bar is missed until the next check. Data stays safe: `org_store::save` re-verifies the hash on every write. Task 4b's first bullet owns the fix ("`checked` drops its answer when `buffer_of(path)` is no longer that buffer").
2. **The capture preflight and the move engine also compare editors** (`capture_file.rs:508` `capture_buffer_pre`; `outline_move.rs` `buffer_pre`/`BufSide`). A focus change between the preflight and the apply gets a refusal, with the misleading text "changed on disk". It never causes a wrong write. Task 4c owns it (Global Constraints, "Buffer identity, not editor identity").
3. **Fold memory with two views of one file.** `remember_all` at quit records each view in open order, so the last one wins. A non-last close also writes its view's folds to `view-memory` (`close_panel` → `remember`). This affects fold memory only.
4. **`watch_view` has no `HeadingHover`/`HeadingDrop` arms** (`workspace.rs` `watch_view`). Those `EditorEvent` variants do not exist yet. `PointMoved` is forwarded but only refreshes the selection. Tasks 8 and 9 must add their arms to `watch_view`, not to `sync_active`'s subscription.
5. **`OutlineChanged` and `Message` still go to the active editor's subscription only.** An outline op or echo on a view that is not active, when the workspace drives it through `view_for` (agenda, refile, `outline_move.rs:903/930`), therefore misses the immediate sidebar refresh and its echo. The idle or save refresh catches up later. Before 4a, a tab that was not active behaved the same way.
6. **`rebuilt()` keeps folds by heading index and drops narrowing** (`editor.rs` `rebuilt`, used by `new_view` and `restore_view_state` for a stale `ViewState`). After headings are deleted above, folds can land on the wrong heading. This is cosmetic and documented in the doc comment. `View::new`'s `Remembered` branch zips and filters, so stale indices cannot panic.
7. **Note, not a defect:** an inactive view's `Edited` now restarts the idle timer, so a capture or agenda edit into a background tab is autosaved 2,000 ms later. This matches plan 10's Global Constraint ("2,000 ms after the last edit in any view"). With autosave off it only refreshes the index. `agenda_actions.rs:295`'s explicit `restart_idle_for` is now redundant but harmless: it bumps the tick, and the last tick is the only one that saves.
8. **`Buffer::composing` counts every live view, including a closed view whose entity is still alive.** A probe showed the closed view is dropped at once today, so this does not bite. If something later keeps a closed view alive, its stale `marked` would pause autosave until quit. Quit does not check composition, so the text is still saved then.

## What I checked

- **One save per buffer.** `save_file`, `landed`, `refresh_from_buffer`, `lock_checked` and `dirty_tabs` read through `view_for`, and `landed` calls `mark_saved` once on the buffer. `BufferEvent::Saved`/`PathChanged` repaint every tab and its dirty dot (TabPanel's and `watch_tab_dot`'s buffer subscriptions). There is one `FileState` per path: `split_pane` never calls `opened`, `files.insert` or `check_lock`, and `open_file` of an open path reveals its existing panel.
- **Closing views.** `close_checked` counts `views_of(path)` (live panels with that path and an editor; the disk copy has no path), never `Buffer::view_count`. The non-last check runs before the `quitting` guard, so a split view can close while a prompt is up. The prompt's async tail closes `asked`, held weakly and checked against `live`. `close_panel` never drops a `FileState`.
- **Quit and blur.** `quit_allowed` asks one question with `N` from `buffer_paths` and saves each dirty file once. The focus check and the blur autosave loop over `buffer_paths`, so a second view causes no `again` re-save or second check.
- **Idle timer.** It holds `WeakEntity<Buffer>` and reads the path from the buffer when it fires. After the last view closes, `view_for` is `None`, so nothing is written: an answer of "Close without saving" is never overridden. After a close and reopen, the old tick either mismatches or finds a clean buffer.
- **`Buffer::composing`.** The only callers are `save_file` for `Autosave`/`Blur`, reached from the window-activation observer, the idle-timer task, `lock_checked` (through spawned tasks) and `landed`'s `again`. All of these are top-level contexts; none runs inside an `ed.update`.
- **Lease rule.** `split_pane`'s `cx.new` calls only per-view setters on the new view. `retarget_path`, `reload_tab`, the `set_defaults` and setting loops, and the capture path's `apply` + `fold_arrived` all run as top-level or same-view updates. I found no nested update of one view inside another's.
- **Per-view subscription.** Only the origin emits `EditorEvent::Edited`/`PointMoved`, because `follow` emits neither, so each edit is handled exactly once. `sync_active`'s subscription returns early for both events. Command events are unchanged.
- **`find_tab`/`find_tab_editor` callers** (agenda, capture, refile, links, `file_style`, `outline_move`, `file_bar`, file move). `retarget_path` updates every panel's path and calls `set_path` once. The remaining editor-identity checks only refuse (findings 1, 2). `Basis::Buffer` is the buffer's version, so all views agree on it.
- **`ViewState` version.** `Buffer::swap` bumps the version, so a reload or re-parse makes an older state stale and it is rebuilt. The find's saved state is re-versioned in `carry_replaced`. `follow` ends an open find before mapping.
- **Probes** (temporary tests in `panes_buffer.rs`, all passed, then reverted):
  - Compose in pane 1, close it, type in pane 2: one autosave write (the closed view is dropped, so it does not pause autosave).
  - Autosave on, close the non-last view, then the last: one write, no prompt, no write later from the timer.
  - Last dirty view asked about (autosave off), split, close the asked view by `close_tab` (now non-last, closes at once), answer "Save": one write, and the other view is clean.
  - Blur with two dirty views: one write in total.
- I did not rerun the gate; the brief reports it passed with 962 tests.
