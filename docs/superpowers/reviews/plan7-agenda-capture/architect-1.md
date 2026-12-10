# Plan 7 (agenda and capture): architect ruling, round 1

Plan: `docs/superpowers/plans/2026-11-21-emacsnext-plan7-agenda-capture.md` (as of `9a45450`).
Read against: `CLAUDE.md`; the user requests (sections 1 and 2); plan 8's `MotionEvent` contract; plan 6's key table and timestamp module; plan 5's cross-file protocol; and the code on `loop/plan5-outline`, which contains plan 4 (`en-ext/src/lib.rs`, `org-index/src/{cache,scan,entry}.rs`, `org-store/src/lib.rs`, `org-core/src/ops/todo.rs`, `en-app/src/{app_data,todo_ui,workspace}.rs`, `tools/{gate.sh,org-golden.el}`). I also checked Org 9.7.11's own source (`/usr/share/emacs/30.2/lisp/org/*.el.gz`) and the user's Emacs config (read-only).

**Bar.** A finding blocks if following the plan as written would do any of these:
- break behaviour or tests;
- break a CLAUDE.md rule;
- break the safety boundary: capture inserts only the captured block; the preflight checks for no Emacs lock, no pause, not lossy and disk equal to the basis; writes go through `org_store` or the open tab's buffer; captured text is never lost; a buffer with other unsaved edits is never saved;
- make a task impossible for one implementer in about 30 turns.

Everything else is a numbered minor.

## Verdict: APPROVED WITH FIXES

The design is right.
- **One door.** Closed files go through `org_store::save` with `Expect::File(load.disk)`. Open files change only in the buffer and reach disk only through `save_file`.
- **Basis rule.** Every agenda row carries a `HeadingRef` and `Basis`, and plan 5's refusal applies to it.
- **Filing confirmation.** The panel stays open until the filing is confirmed.
- **Dirty buffers.** Capture never saves a dirty buffer.
- **Nothing is evaluated.**

Eleven findings block. All eleven are applied to the plan in this round. Four product calls go to the user (below). Each has a default the plan now follows.

## Checks asked for

- **Datetree and target creation.** The missing heading and the datetree levels are created inside the one insert, which is right. But Org 9.7 *deletes* bytes in two places, so "Emacs wins" contradicts "pure insert". See B2.
  - `org-capture-empty-lines-before`/`-after` remove the existing blank and whitespace-only lines at the insertion point, then insert exactly `n` new ones.
  - `org-datetree-insert-line` runs `delete-region` over the whitespace before a new year, month or day heading.

  Two more facts for the driver:
  - Org puts datetree levels in date order, not at the end of the file.
  - Day and month names come from `format-time-string` `%A`/`%B`, so they depend on the locale.
- **CRLF/BOM.** The plan says a capture "takes CRLF", but it never says where the conversion happens. The panel's scratch editor is LF. `%i` from a CRLF tab and `%c` from the Windows clipboard bring `\r\n` with them, so a naive LF-to-CRLF conversion writes `\r\r\n`. Fixed as m6: expansion is LF-only, and `capture_place` converts to the document's newline. The BOM tests are adequate.
- **Crash between draft and write.** There are three holes (B5):
  - The draft is written after a 500 ms debounce, so a crash during a closed-file write can lose the last keystrokes.
  - A crash after the write but before the draft is deleted offers the draft again, and resuming it files the capture a second time.
  - The draft cannot be deleted at all: `AppData` has only `new`/`read`/`write`, and the gate's grep forbids `remove_file` outside `app_data.rs`.
- **Agenda performance.**
  - The shared interface `build_agenda(files: &[&FileEntry], ..)` cannot be moved to `background_spawn`. The index is a plain `Option<Index>`, not an `Arc` (`workspace.rs:150`), so the only way to get the data off the main thread is to clone every entry on every request. Fixed in B7 with an `Arc` snapshot that is updated per file.
  - The 50 ms budget and the viewport rule are otherwise fine.
- **Repeaters and warning days against Emacs.** The golden drivers would record the real date, not 2026-11-21 (B1). Org's agenda, repeat shift and datetree all read `org-today`. It calls `time-since`, which calls the C primitive `time-subtract` with a nil time, so it reads the C clock. I ran this check with `/usr/bin/emacs --batch -Q`: with `current-time` advised to 2026-03-05, `(org-today)` still gave 2026-11-21 (the real date), and so did `(format-time-string "%F %R")`.

  The plan's fixed date also happens to be today's date. So a driver run today would look right, and a run on any other day would quietly produce different goldens.

  Two Org rules in the Builder's calls are wrong, and I corrected the text (m1, m2):
  - An upcoming deadline shows only on today and on its own day. It does not show on the days in between (`org-agenda-get-deadlines`: `((not today?) (throw :skip nil))`).
  - The leads are Org's formatted leaders.
- **Cache version bump.**
  - The constant is `cache.rs`'s private `const VERSION: u64 = 2`. The plan's `pub const CACHE_VERSION: u32` does not exist.
  - The cache is keyed by root only. `start_index` already skips the cache for custom `Defaults` because "the cache does not record the defaults its entries were parsed with". `plain_stamps` has the same problem, and the plan did not handle it (B6).
- **The key-context addition.**
  - `Agenda` is a mechanical extension. It is a new view with its own rows, the same pattern as plan 4's `FindBar > Input`, `TodoSelect` and `SettingsPage`, which are already in `en-ext` but not in CLAUDE.md's list.
  - `CapturePanel` had no rows at all. It now holds the abort rows (B3). Task 15 brings CLAUDE.md's list up to date with all five.
  - This needs no question for the user.

## Blocking findings

1. **The golden drivers pin the wrong clock, and one golden cannot be made (Tasks 4, 6, 7).**
   - Advice on `current-time` and `decode-time` does not reach `org-today`, which goes through `time-since` to `(time-subtract nil …)` and the C clock. It also misses `format-time-string`, `time-less-p` and `time-subtract` when they are called with a nil time. Those calls are in `org-agenda-get-*`, in `org-auto-repeat-maybe` (the `.+` and `++` shifts, and `time-less-p nil` for hour repeats), and in the datetree target.
   - `org-auto-repeat-maybe` calls `y-or-n-p` after 10 shifts. In batch that blocks or errors.
   - The day and month names follow the locale.
   - The dailies golden cannot be made: `file+head` belongs to org-roam, not Org, and `-Q` loads no packages.

   *Fix (applied).* All three drivers start from plan 4's `tools/org-golden.el` hygiene: `/usr/bin/emacs --batch -Q`, a temp `HOME` and `XDG_CACHE_HOME`, no lock, backup or auto-save files, `</dev/null` and `timeout 60`. On top of that:
   - pin with `:override` advice on `current-time` and `org-today`;
   - add `:filter-args` advice that replaces a nil time with the fixed instant on `format-time-string`, `decode-time`, `time-subtract`, `time-less-p`, `time-convert` and `float-time`;
   - run `LC_ALL=C` with `system-time-locale "C"`;
   - bind `y-or-n-p` to `t`.

   A self-check runs before any case, because this Emacs is native-comp and native code can bypass advice on a C primitive. It pins 2001-01-01, asserts `(org-today)`, `(format-time-string "%F %R")`, `(decode-time)`, `time-less-p nil` and `time-subtract nil` against the pinned time, then pins 2026-11-21 14:03 and asserts all of them again. It exits non-zero on any mismatch. Checking a second date catches a pin that only looks right because today is 2026-11-21.

   The dailies cases change. The existing-file case is an Org `file` target golden. The new-file case is a hand-written expected file built from the head text in the user's org-roam config, with a comment saying it is not an Emacs golden.

   Our rule for the 10-shift prompt: no prompt; shift until the date is in the future.
2. **`:empty-lines` and datetree creation delete bytes in Org, so "Emacs wins" breaks the pure-insert boundary (Task 7).** The user's own template uses `:empty-lines 1`. Every target with two blank lines at the insertion point, or with a whitespace-only line there, would make Emacs's golden fail `capture_is_pure_insert`, and the implementer could not satisfy both rules.

   *Fix (applied).* The safety boundary wins over Emacs for this one rule.
   - **`:empty-lines n`** pads up to `n` blank lines (empty or whitespace-only) on each side by inserting only the missing ones. It never removes any.
   - **A new datetree heading** is inserted without removing the whitespace before it.
   - **Goldens where Emacs removed bytes** are listed in `KNOWN_DIFFS` in `tests/capture.rs`, each with a comment. For those cases the test asserts two things: our result is a pure insert, and it equals Emacs's result once every blank or whitespace-only line is dropped from both.
   - **The `empty_lines_before_after` test** is reworded to match.
   - **Open question 7** records this as a product call.
3. **Three key rows fail the `en-ext` tests or do not exist (Task 8).**
   - (a) The Windows `escape` row for `editor::capture_abort` in `OrgEditor` shadows `app::leave_zen` (`escape`, `Workspace`), so `shadowed()` fails `no_shadowing`. The macOS abort key also disagreed between the two places it is stated: `Escape` in one, `ctrl-c ctrl-k` in the other.
   - (b) `editor::save` does not exist. Save is `app::save` in `Workspace` (`alt-s`/`ctrl-x ctrl-s`, `ctrl-s`, `cmd-s`). As written, `Ctrl+S` in the panel would save the tab underneath and not file the capture.
   - (c) Windows `ctrl-alt-c` for `app::capture` (`Workspace`) collides with plan 6's Windows `editor::ctrl_c_ctrl_c` (`ctrl-alt-c`, `OrgEditor`). That is another `no_shadowing` failure once both plans land.

   *Fix (applied).* The capture commands are bound like this:

   | Command | Emacs | Windows | macOS |
   |---|---|---|---|
   | `capture::finalize` | `C-c C-c` (role arm of `editor::ctrl_c_ctrl_c`) | every `app::save` key | every `app::save` key, and `C-c C-c` |
   | `capture::refile` | `editor::refile`'s role arm | `editor::refile`'s role arm | `editor::refile`'s role arm |
   | `capture::abort` | `ctrl-c ctrl-k` | `escape` | `escape`, `ctrl-c ctrl-k` |

   - **`capture::finalize`** also runs whenever `app::save`'s handler sees focus inside the capture panel, from any preset, key or M-x. The role arm of plan 6's command is reached in every preset that has its key.
   - **`capture::abort`** gets rows in context `CapturePanel`. That context now wraps the header and the editor, so it sits between `OrgEditor` and `Workspace`. No new `OrgEditor` row is added, and `editor::capture_abort` is dropped.
   - **The Windows keys move to `ctrl-shift-a` (agenda) and `ctrl-shift-c` (capture).** Both are free in `en-ext` and in plans 5, 6, 8 and 9. They also avoid the AltGr chords `ctrl-alt-a`/`ctrl-alt-c`, which type `á`/`©` on US-International. This is now open question 6.
   - **The `editor::ctrl_c_ctrl_c` stub**, if Task 8 needs one, copies plan 6's row exactly (id, M-x name, keys in all three presets).
   - **New tests:** `save_in_panel_files_capture_not_tab` (`save_file` is never called for the tab underneath, and `file_writes()` stays 0 until filing) and `abort_rows_in_capture_panel_only`.
4. **Prompt fields in the panel header had no keys and no commit rule (Tasks 8, 9).** `%^{…}` answers "land in the text", but the plan says nowhere when that happens, which key confirms a field, or what re-expanding does to text the user has already typed. Any answer to those questions would need new key strings that are not in `en-ext`.

   *Fix (applied).* Prompts are asked in the minibuffer before the panel opens, one after another, as Org does. A free-text prompt uses plan 3's minibuffer, and a prompt with choices uses completing-read, both in the existing `Minibuffer > Input` context.
   - `mb::quit` there cancels the capture: the echo is `Capture cancelled`, nothing is written, and no panel is shown.
   - The header shows the answers read-only.
   - `expand` runs once, with every answer known.
   - `CapturePanel` holds no `Input`.
5. **Drafts could not be deleted, could lose the last keystrokes, and could file a capture twice (Tasks 10, 11).**
   - `AppData` has no delete, and the gate forbids `remove_file` outside `app_data.rs`.
   - Because of the 500 ms debounce, a crash during a background write loses up to 500 ms of typing.
   - A crash after the write and before the draft is deleted re-offers text that is already in the file.
   - Task 10's `refused_keeps_panel_and_text` asserts "the draft still present", but drafts only exist from Task 11a on. That is a forward dependency, so Task 10 cannot pass on its own.

   *Fix (applied).*
   - `AppData::remove(name)` is added in `app_data.rs`, with the same name rule as `write`.
   - At `Filing`, before the preflight, the draft is written synchronously with `filing: Some(rel)`. A refusal resets it to `None`.
   - When a draft with `filing: Some(rel)` is found at startup, the offer reads `Resume the unfinished capture? It may already be in <file>`.
   - Task 10a leaves a `draft_filed()` hook that does nothing until Task 11a. The draft assertion moves to Task 11a's `draft_deleted_only_after_filing`.
   - New Task 11a tests: `draft_flushed_at_filing` and `crash_after_write_offers_with_warning`.
6. **A `plain_stamps` toggle reuses stale cache entries, and the version constant is misnamed (Task 2).** The cache reuses an entry when the file's `(size, mtime)` is unchanged. After the setting is toggled, unchanged files keep entries that have no stamps, or stamps that should be gone. "`file_entry` takes one more option" also leaves the `en-app` callers unnamed.

   *Fix (applied).*
   - `IndexOptions` and `Index` gain `plain_stamps`.
   - The cache header records it, and a mismatch is treated like an old version: a full scan, no error.
   - `cache.rs`'s `VERSION` goes up by one: from 2 to 3, or one more than whatever main has.
   - Every `file_entry` caller passes the option (`scan.rs` `read_entry`, and the `en-app` buffer-refresh and `set_entry` paths; grep the callers).
   - New test: `plain_stamps_toggle_rebuilds`.
7. **Four shared interfaces could not be built as written.**
   - `build_agenda`/`todo_list` take borrowed `&[&FileEntry]`, which cannot cross to `background_spawn` (see "Agenda performance").
   - `HeadingEntry` is meant to hold org-core's `Timestamp`, but org-core has no serde and `FileEntry` is serialised.
   - `Ctx` holds `&dyn Fn`, which breaks CLAUDE.md's derive rule for public types.
   - Several public types (`Expanded`, `Prompt`, `Filter`, `TodoRow`, `ViewId`, `FileTarget`, `AgendaOutcome`) had no derives.

   *Fix (applied).*
   - org-index gains `AgendaSource`: per file, an `Arc<[SourceHeading]>` holding each heading's rel path, offset, level, olpath, keyword, done flag, priority, inherited tags, planning and plain stamps. It is built once per index change and rebuilt for one file when that file's entry changes. A clone is cheap, so it can be sent to `background_spawn`.
   - `build_agenda`, `todo_list` and the match view take `&AgendaSource`.
   - org-index stores planning as its own serde type, `IxStamp`, converted with `From<&Timestamp>`.
   - `Ctx.new_id` becomes a `String` (the id to use for `${id}`, generated by the caller).
   - Every public plan-7 type derives `Debug, Clone, PartialEq, Eq`.
8. **Task 6 breaks plan 4's test and names the wrong file.**
   - `set_todo`, `log_plan` and `has_repeater` are in `crates/org-core/src/ops/todo.rs`, not `todo_log.rs`.
   - `crates/en-app/tests/todo.rs::repeater_message` asserts `* DONE x` and the old `REPEATER_MESSAGE`. The `has_repeater` branch in `todo_ui.rs` produces that message.

   *Fix (applied).* Task 6 lists those files and updates `repeater_message` to the new behaviour, with Org's `Entry repeats: …` text from the golden. The Task 6 tests also cover Org's other rules:
   - a non-repeating SCHEDULED next to a repeating DEADLINE is removed;
   - a repeating plain stamp in the body is shifted;
   - `REPEAT_TO_STATE` is honoured;
   - `NEXT` returns to the head of its sequence;
   - the log line uses plan 4's padded `- State "DONE"       from "TODO"       [..]` form.
9. **Two motion event types (Tasks 9, 12, 13, 14).** Plan 8 declares itself the owner of the one hook, `MotionEvent` in `crates/en-app/src/motion/events.rs`, with plan 7's variants already in it: `CaptureOpened`, `CaptureFiled { file, heading_offset }`, `CaptureAborted` and `AgendaViewChanged { from, to: String }`. Plan 7 defined a second type, `UiEvent`, in `ui_events.rs`.

   *Fix (applied).*
   - Plan 7 defines no event type. It emits plan 8's variants from `Workspace`.
   - If plan 8's Task 2 has not landed, Task 9a creates `motion/events.rs`, holding plan 8's enum verbatim, and a `motion/mod.rs` with only `pub mod events;`. Plan 8 adds its files around them later.
   - `CapturePhase` stays as panel state (`capture_phase()`).
   - The event tests now assert the state at the moment each event fires.
   - `AgendaRows`, `Filing` and `Refused` have no event in plan 7. They are coordination items for plan 8 (below).
   - `CaptureFiled` fires when the filing is confirmed: on disk, or in the buffer for a dirty target. For the dirty case that is not "after the save", so plan 8 needs a coordination note.
   - `AgendaViewChanged` uses `ViewId`'s string form.
10. **A tab opened during a closed-file write could overwrite the capture (Task 10).** The plan said `FileState.expect` "is set from the door's returned `Disk`". Suppose a tab loaded the *old* bytes while the door was writing. Its expect would then be the new disk, its next save would pass the hash check, and that save would remove the captured entry. Plan 5 says the opposite: "its next save is hash-checked".

    *Fix (applied).* The tab's expect comes from its own load and never from the door's `Disk`, as in plan 5. New test: `tab_loaded_old_bytes_conflicts_on_save`.
11. **Five tasks were too big for one ~30-turn implementer.**
    - Task 7: the expander, the placement ops, the golden driver and about 30 tests.
    - Task 9: en-editor's role, the settings, the panel, the picker, the phases and the keys.
    - Task 10: the high-risk engine, with 4 cases and 18 tests.
    - Task 13: jump, the closed and open state-change paths, repeaters and events.
    - Task 11: crash-safe drafts with their seams, and refile from capture with plan 5's picker and basis checks.

    *Fix (applied).* They are split into 7a/7b, 9a/9b, 10a/10b, 11a/11b and 13a/13b. Letter suffixes keep every other task number. The File map, the Review Focus pointers and every Consumes line are re-pointed.

## Minors

Applied:

1. Deadlines: an upcoming deadline shows on today and on its own day only, per Org's source. The text that said "every later day of the view" is corrected.
2. Leads are Org's leaders, formatted as Org formats them: `Scheduled: `, `Sched.%2dx: `, `Deadline:  `, `In %3d d.: ` and `%2d d. ago: `. The golden compares them with trailing spaces trimmed.
3. New golden cases:
   - agenda: a stamp in a src block, a stamp in a property drawer;
   - INBOX targets: INBOX at level 2, `* TODO INBOX :tag:`, the case `Inbox`;
   - entry types: `item`, `checkitem` and `plain`;
   - datetree: a day inserted between two existing days, a year inserted before a later year;
   - repeat: the Org rules listed under B8.

   Task 2's "stamp in a source block is ignored" is now provisional: Task 4's golden decides it.
4. `Head` paths: the expanded name must be relative, contain no `..`, end in `.org` and pass `is_indexed_path`. Its parent, once canonicalised, must lie inside the canonical root. The write guard applies.
5. A new file is written with `"\n"` newlines (CLAUDE.md: CRLF only when the first line ending is CRLF).
6. Newlines: `expand` output is LF-only (`\r\n` and a lone `\r` in `%i`, `%c` and `%x` become `\n`), and `capture_place` converts LF to the document's newline. New tests: `crlf_initial_into_lf_target` and `lf_text_into_crlf_target`.
7. Refile from capture:
   - the `DestRef`'s basis and `heading_matching` decide the heading, never its title (plan 5's rule);
   - it works for `entry` templates only, with Org's message otherwise;
   - it deliberately files straight into the destination, where Org files into the template target first and refiles from there.
8. A state change on a closed file loads the file after every prompt (fast selection and note) is answered. The basis is checked against that load.
9. `index_time_budget` is `#[ignore]` and runs in `gate.sh --full`, as plan 4's budgets do.
10. The `Agenda` row for `escape` is dropped. It hid `app::leave_zen` while the agenda had focus.
11. Task 15's Emacs comparison sets `org-capture-templates` explicitly (see Q1).
12. Overlap with plan 6's timestamp module:
    - there is one `org_core::timestamp` module;
    - whichever plan lands second extends the module and does not rename the other plan's public fields;
    - plan 7's `Date`, `Repeater` and `Warning` are added beside plan 6's tuple fields if plan 6 is first.
13. Task 15's CLAUDE.md update lists every key context in code, plan 4's three included.
14. The `AgendaSource` per-file rebuild (including inherited tags) runs in the background task that computes that file's `file_entry`, and the main thread only swaps the `Arc`. Otherwise a 2 s buffer refresh of a large journal would do O(headings) work on the UI thread.
15. Task 9b says the panel renders inside the `Workspace` key context (`Workspace > CapturePanel > OrgEditor`), so `app::save` and the Workspace rows reach it.

Ledgered, not applied:

16. Agenda `m` (month) differs from Org, where `m` marks a row and `v m` is the month view. The same goes for `\` against Org's `|`. Both are kept as written. The user's check will show whether they matter.
17. Org's `%a` adds a description (`[[file:…::*H][H]]`) and uses `id:` only when `org-id-link-to-org-use-id` is set. The plan's form is fine for plan 7.
18. Task 12 `rows_come_from_the_index` asks for "a read counter". No such counter exists, so the implementer adds a test seam that counts `org_store::load` calls.
19. A capture filed into a dirty buffer is only as safe as that buffer's other edits. No buffer crash recovery exists, and autosave, which is on by default, covers it within 2 s. This follows open question 4's default.
20. `Ctrl+Alt` keys elsewhere (plan 6) still meet the AltGr problem. That is plan 6's to rule on.
21. The agenda rebuild after every index refresh of an open, dirty file (about every 2 s while typing) runs only while an agenda tab exists. Task 12 says so.

## Questions for the user

- **Q1. Which `t` template is "yours"?** In the user's Emacs config, the form `'(("t" "Todo" entry (file+headline "~/org/tasks.org" "INBOX") "* %?%i\n" :empty-lines 1))` is a bare quoted list. It is never assigned to `org-capture-templates`, and no other file sets that variable. So your Emacs actually uses Org's built-in fallback: `* TODO %?\n  %u\n  %a` under `* Tasks` in `org-default-notes-file`. Your `~/org/tasks.org` does start with `* Tasks` and has no `INBOX`. Under the plan's default, the first capture into your real file adds a new `* INBOX` at its end.
  - *Default (kept):* the INBOX template you wrote.
  - *Alternative:* match what Emacs does today (`Tasks`, `* TODO`, `%u`, `%a`).
- **Q2. The Windows keys.** `ctrl-alt-c` collides with plan 6's `C-c C-c` key, and `ctrl-alt-a`/`ctrl-alt-c` are AltGr letters on international layouts.
  - *Default (applied):* `Ctrl+Shift+A` for the agenda and `Ctrl+Shift+C` for capture.
- **Q3. `:empty-lines` and datetree whitespace.** Org deletes extra blank lines at the insertion point. The plan never deletes, and pads only what is missing.
  - *Default:* never delete. The cost is that a file which already has two blank lines there keeps them.
- **Q4. Prompts.** `%^{…}` prompts are now asked in the minibuffer before the panel opens, as in Emacs. The original plan put them in the panel header.
  - *Default:* the minibuffer.

## Coordination (not for the user)

- **Plan 8's ruling.**
  - `CaptureFiled` means "filed and confirmed", which for a dirty target is not "after the save succeeded". Plan 8's Task 7 comment should change to match.
  - If plan 8 wants row enter/leave motion in the agenda, a refused-capture shake or a filing-start effect, it adds those variants itself (`AgendaRowsChanged`, `CaptureRefused`, `CaptureFiling`). Plan 7 does not define them.
- **Plan 6's ruling.**
  - Its Windows `editor::ctrl_c_ctrl_c` `ctrl-alt-c` is now free of plan 7.
  - Its `timestamp.rs` and plan 7's must be one module (m12).
  - Its `MotionCue` in en-editor is a third motion type next to plan 8's `MotionEvent`.

## Final task list

1, 2, 3, 4, 5, 6, 7a, 7b, 8, 9a, 9b, 10a, 10b, 11a, 11b, 12, 13a, 13b, 14, 15 (20 tasks; the Opus branch review is still at Task 15).
