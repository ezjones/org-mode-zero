# emacsnext Plan 7 — Agenda and capture — Implementation Plan

Loop label / slug: `plan7-agenda-capture`. High-risk (capture inserts into user files, possibly one open in a tab with unsaved edits; the agenda's state change writes a heading of a file that may be closed): one Opus review of the branch before it lands (Task 15).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Org's agenda and capture, from the index and the one write door:
- a day or week agenda (scheduled items, deadlines with their warning days, repeaters expanded, overdue items, a time grid like the user's config);
- a global TODO list over the whole org folder, filtered by tag, keyword, priority or text;
- jump from any agenda row to its heading;
- change a row's TODO state from the agenda with the same logging as `C-c C-t`;
- `C-c c` capture with templates (target file plus heading, file top, datetree, or a new file; `%?` `%U` `%a` `%i` and the other placeholders), `C-c C-c` files, `C-c C-k` cancels, `C-c C-w` refiles from the capture;
- named surfaces, stable ids and plan 8's one event type (`MotionEvent`, owned by plan 8) emitted at the right moments, so plan 8's motion layer can animate the capture panel (open, file away into the sidebar target) and agenda view changes without touching their logic.

> Architect round 1 (`docs/superpowers/reviews/plan7-agenda-capture/architect-1.md`) applied: B1–B11 and minors 1–15. Tasks 7, 9, 10, 11 and 13 are split into a/b.

**Architecture:**
- **org-core** gets: `timestamp.rs` (active/inactive timestamps, ranges, repeaters, warning periods, planning lines), `repeat.rs` (marking a repeating task done: Org's shift-and-reset), `capture.rs` (template parse and expand, and the pure placement ops: file top/end, under a heading, olp, datetree, new file text). Emacs 30.2 makes goldens for all three, and where it disagrees, Emacs wins.
- **org-index** gets: planning dates, priority and done-state per heading (cache version bump; `plain_stamps` recorded in the cache header), `AgendaSource` (an `Arc` snapshot of the headings the agenda and lists need, sendable to `background_spawn`), `agenda.rs` (the pure agenda engine) and `todo_list.rs` (global list and filters). No GPUI, no writes.
- **org-store** is unchanged. Capture and agenda writes go through `org_store::save` (closed files) or an open tab's `save_file` (open files), never another path.
- **en-ext** gets the commands, keys and menus; two new key contexts (`Agenda`, `CapturePanel`).
- **en-editor** gets an editor *role* (`Normal` or `Capture`): a capture editor is an ordinary `OrgEditor` over a scratch document that is not a file.
- **en-app** does the rest:
  - `capture.rs`: panel state, template picker, the `CapturePhase` machine;
  - `capture_file.rs`: the filing engine (the high-risk code);
  - `capture_draft.rs`: crash-safe drafts in the app data folder;
  - `agenda_view.rs`: the Agenda tab;
  - `agenda_actions.rs`: jump, state change, repeater;
  - no event type of its own: it emits plan 8's `MotionEvent` (`crates/en-app/src/motion/events.rs`, owned by plan 8; Task 9a creates that file with plan 8's enum verbatim if plan 8 has not landed).

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0`, plan 1–5 crates. No new dependencies, except possibly `uuid` or `getrandom` for the `:ID:` of a new daily file, and only if it is already in `Cargo.lock` (Task 9a checks; org-core never needs one).

Emacs 30.2 (`/usr/bin/emacs`, Org 9.7.11) runs only in `tools/` scripts to make goldens. Tests and the gate never need it.

**Spec:** `docs/superpowers/specs/2026-11-17-emacsnext-design.md`, and `docs/superpowers/specs/2026-11-21-emacsnext-user-requests.md` sections 1 (agenda, capture) and 2 (motion: "capture panels show up animated"). The plan argues from:
- "org-index" (the folder index is the agenda's data source);
- "org-store" and the cross-file protocol of plan 5 (one door, hash check, Emacs locks, never lost);
- "Keys" and the registry rules (one place for key strings);
- the roadmap (plan 7 is not in its table yet; Task 15 adds the row).

**Base:** written against `loop/plan5-outline` (which contains plan 4). Plans 4 and 5 are merged to main before Task 1 starts. This plan uses from them:
- plan 4: `org_store::{load, save, Expect, emacs_lock}`, `save_file(path, Why, cx)`, `FileState` and `Pause`, `set_todo` and `TodoHow`, `todo_select` (the fast-selection popup), `Workspace::set_clock`, `EditKind`, the write guard;
- plan 5: `Basis`, `HeadingRef`, `outline_move`'s preflight, `org_core::{insert_at, Dest, heading_matching}`, `refile_ui` (the refile picker), `LinkTarget` and `link_home`, `which_key`.

If a name changed on main, follow main and say so in the task report. Plan 6 (editing basics: dates, checkboxes) may land first or after. There is one `org_core::timestamp` module. Whichever of plans 6 and 7 lands second extends it and never renames the other plan's public fields. If plan 6 is first, Task 1 adds `Date` and its methods, `Repeater.kind`, `Warning.first_only`, `timestamps_in` and `planning_of` beside plan 6's fields, maps the names in its report, and writes no second parser.

## Open questions for the user

Each has a default. The plan is written to its default, so work does not wait on an answer.

1. **Which files are agenda files.** Your Emacs has `org-agenda-files` commented out, so `C-c a a` there has no list.
   - *Default:* every indexed file under the root. Setting `agenda_files` (list of folders or files relative to the root; empty = all) and `agenda_exclude` (list of folders, default empty) narrow it.
   - A heavy `dailies/` folder may drown the agenda in old TODOs. Say if you want it excluded by default.
2. **Plain timestamps in the agenda.** Org's agenda also lists a heading that has a bare active timestamp (`<2026-11-21 Sat 10:00>`) in its title or body, not only SCHEDULED and DEADLINE.
   - *Default:* yes, for timestamps in a heading's own text up to the next heading (setting `agenda_plain_timestamps`, default `true`). Task 2 measures the index scan; if the full-corpus index time grows more than 10%, the default becomes `false` and the report says so.
3. **What `C-c c` does.** Your Emacs binds `C-c c` straight to template `t` (`org-capture nil "t"`). The user's Emacs config holds a template: an entry `* %?%i` filed under `INBOX` in `tasks.org`, with one blank line around it. That form is a bare quoted list, though. It is never assigned to `org-capture-templates`, and nothing else sets that variable. So your Emacs actually uses Org's built-in fallback: `* TODO %?\n  %u\n  %a` under `* Tasks` in `org-default-notes-file`. Your `~/org/tasks.org` starts with `* Tasks` and has no `INBOX`. Under this default, the first capture into it adds a new `* INBOX` at its end.
   - *Default:* the INBOX template you wrote. Say if you want what Emacs does today instead (`Tasks`, `* TODO %?`, `%u`, `%a`). Setting `capture_default` is `"t"`, so `C-c c` opens that panel at once; with `capture_default` empty it opens a template picker. `M-x org-capture-select` always opens the picker. A second default template `d` (Daily) ports your org-roam dailies capture (`* %<%H:%M> %?` in `dailies/<date>.org`, a new file gets `:ID:` and `#+title:`).
   - Say if you want `d` left out until the roam plugin exists.
4. **A dirty target buffer.** When the target file is open with unsaved edits, plan 5's refile saves both files. Capture is different: you are mid-thought elsewhere.
   - *Default:* the captured text is added to the buffer as one undo step and the file is **not** saved (`Captured to <file> (unsaved: the file has other changes)`); you save it yourself or autosave does. A clean open buffer or a closed file is saved at once. The draft (Task 11a) keeps the text safe until the filing is on disk or in the buffer.
5. **Repeaters on DONE.** Plan 4 only shows a message when a repeating task is marked done. Org shifts the timestamp and resets the state.
   - *Default:* Task 6 implements Org's behaviour (shift the SCHEDULED/DEADLINE/active stamp, state back to TODO, a `- State "DONE" from "TODO" [..]` log line, `:LAST_REPEAT:`), checked against Emacs. It applies to `C-c C-t` and to the agenda's `t` alike.
6. **Agenda keys on Windows.** Agenda keys are single letters (`t`, `f`, `b`, `r`, `d`, `w`) in the read-only Agenda tab, so no Windows `ctrl-c` / `ctrl-x` prefix is needed. Windows has `ctrl-shift-a` for the agenda and `ctrl-shift-c` for capture. (`ctrl-alt-c` is plan 6's Windows `C-c C-c`. On US-International and other AltGr layouts, `ctrl-alt-a` and `ctrl-alt-c` are the keys that type `á` and `©`.)
   - *Default:* as written. Say if you want others.
7. **Blank lines around a capture.** Org's `:empty-lines 1` *deletes* extra blank or whitespace-only lines at the insertion point before it inserts exactly one. Creating a datetree heading also deletes the whitespace before it.
   - *Default:* capture never deletes a byte. It pads up to the asked number of blank lines and keeps any extra. A file that already has two blank lines there keeps both. The goldens where Emacs deletes are listed as known differences.
8. **Template prompts.** `%^{Who|me|you}` is asked in the minibuffer before the panel opens, one prompt after another, as Emacs does.
   - *Default:* as written. `C-g`/Escape in a prompt cancels the capture.

## Builder's calls (decided here; the user can override)

- **What the user's config says, ported as defaults (templates live in settings, not elisp):**
  - `C-c a` runs `org-agenda nil "a"`, the weekly agenda. Default span 7 days starting on Monday (Org's default). Your `org-agenda-time-grid` is `((daily today require-timed) (800 1000 1200 1400 1600 1800 2000) " ┄┄┄┄┄ " "┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄")` and the now line is `◀── now ─────────…`. The grid shows only on today, only when the day has a timed item, and the engine returns it as data.
  - `org-agenda-tags-column 0`: tags sit right after the title. The block separator is `─`.
  - `C-c c` runs `org-capture nil "t"` (open question 3). `org-default-notes-file` is `~/org/tasks.org`, which becomes `tasks.org` under the index root.
  - `org-insert-heading-respect-content t`, `org-startup-folded t` stay plan 4/5 matters. A filed capture arrives folded in an open buffer.
- **The agenda is a tab, not a file.** It is a new `TabContent::Agenda`, like plan 3's `Collect` tab: `active_path` is `None`, history skips it, and one agenda tab exists at a time (`C-c a` again focuses it). Views inside it: `agenda` (day/week/fortnight/month by span), `todo` (the global list), and `match` (a tag/property match), switched by keys. A view switch changes the tab's state and emits `MotionEvent::AgendaViewChanged` (plan 8).
- **Agenda semantics** (Emacs 30.2's, fixed by the goldens in `crates/org-index/tests/golden/agenda/`, which replaced the first draft of this text):
  - SCHEDULED shows on its own day, past or not. An undone SCHEDULED whose date is before today also shows on today as `Sched. <n>x:` (n = days since the stamp's own date, even for repeaters), and only there with that lead; its other rows keep `Scheduled:`. All undone rows of a stamp dated before today are Org's `past-scheduled` (`RowKind::Overdue`), later repeat occurrences included. A stamp dated today or later is `scheduled`.
  - DEADLINE shows on its own day as `Deadline:`, past or not. From `deadline - warning days` on, it also shows on today only as `In <n> d.:` (`RowKind::Upcoming`). A past undone deadline shows on today as `<n> d. ago:` (`RowKind::Overdue`, n from the original date) as well as on its own day. A stamp's own `-3d` (or `--3d`, first only) replaces the 14-day default; a repeat of it shows on its own days only.
  - Leads are Org's leaders: `Scheduled:`, `Sched.%2dx:`, `Deadline:`, `In %3d d.:` and `%2d d. ago:`. `AgendaRow.lead` has trailing spaces trimmed; the leading space of ` 4 d. ago:` stays.
  - A repeater (`+1w`, `++1w`, `.+1w`, a `/3d` limit too) shows on its own date and on every occurrence after today inside the view; occurrences before today do not show. A past repeating item shows today as the single `Sched. <n>x:` row and no time; other rows show the time.
  - A DONE item with a planning date shows on its own day only, with its DONE keyword and no today row.
  - Plain active timestamps show in the body and in `:PROPERTIES:` drawers, not in `#+begin_src` blocks, not inactive ones; one next to a SCHEDULED gives a second row. A date range `<a>--<b>` (also on a planning line) gives a `(i/n):` row on each day it covers.
  - Within a day, rows sort as `time-up` (untimed last), then `priority-down` using Org's score (cookie A 2000, B 1000, C 0, no cookie = B; plus `99 + days since the stamp's date` for scheduled rows and the days late for `d. ago` rows, minus the days left for `In n d.` rows), then category; the sort is stable. A time range is a start/end pair.
  - **Category** is `#+CATEGORY:` or else the file name without `.org`. A heading's own `:CATEGORY:` property is not used in plan 7.
  - **Tags** are inherited from parents and from `#+FILETAGS:` (Org's default `org-use-tag-inheritance t`). Filtering and the global list use them.
  - **Today** comes from `Workspace::clock()`. `org-extend-today-until` is 0.
- **Index additions, not a second scan.** Planning dates, priority and a done flag are parsed during the existing `file_entry` pass from the planning line the outline already finds. Plain active timestamps (open question 2) are found in the same pass over the section bytes.
  - The cache format version rises: `cache.rs`'s private `VERSION`, 2 on plan 5's branch, goes up by one, so old caches are rebuilt and never misread.
  - `plain_stamps` lives in `IndexOptions` and `Index` (like `defaults`), and the cache header records it. A cache written with the other value is not read, exactly like an old version. Otherwise toggling the setting would keep stale entries for every unchanged file.
  - Every `file_entry` caller passes the option. That means `scan.rs`'s `read_entry` and en-app's buffer-refresh and `set_entry` paths; grep the callers.
- **The agenda's data crosses threads as a snapshot.** The index is a plain `Option<Index>` on the workspace, so borrowed `&FileEntry`s cannot go to `background_spawn`.
  - org-index builds an `AgendaSource`: per file, an `Arc<[SourceHeading]>` with each heading's offset, level, olpath, keyword, done flag, priority, inherited tags (parents plus `#+FILETAGS`), planning and plain stamps, plus the file's category and basis. It covers every heading, because the match view (`org-tags-view`) needs headings without a keyword too.
  - It is built once per index change, and only the changed file is rebuilt on `set_entry`/refresh.
  - A clone is a few `Arc` copies.
  - `build_agenda`, `todo_list` and the match view take `&AgendaSource`.
- **The agenda never reads a file.** All rows come from the index. A write's basis (below) is what protects against a stale row.
- **State change from the agenda writes the heading the row points at, and only that.**
  - Each row carries a `HeadingRef` (plan 5's type, path plus offset plus olpath plus `Basis`). For an open file `Basis::Buffer(version)` (Task 2 reuses plan 5's `indexed_version`), for a closed one the index entry's `(len, mtime)`.
  - A row whose basis no longer matches is refused (`The outline changed; nothing was changed`) and the index refreshes. Offsets are never re-found by title for a write. As in plan 5, a matching basis is followed by `heading_matching(offset, olpath)` on the live or loaded text, and a mismatch is the same refusal.
  - A closed file is loaded only after every prompt (fast selection, note) is answered, and the basis is checked against that load.
  - A closed file: `load`, compute with `set_todo` (plan 4, with the same `TodoHow`, logging and clock as `C-c C-t`) and the repeater op, `save` with `Expect::File(that load's disk)`.
  - An open file: the op applies to the buffer as one undo step; saving follows the `autosave` setting exactly like `C-c C-t` in that buffer.
  - The same preflight as plan 5's refile runs first: not lossy, not read-only, no pause, no Emacs lock, not saving, disk equal to what the buffer expects, write guard.
- **Capture is a pure insert.** `org_core::capture_place(doc, target, entry, opts) -> Result<OpResult, CaptureError>` returns splices that only insert bytes (a missing parent heading or datetree levels are part of the one insert, not edits to existing lines). A test proves that every capture's result minus the inserted text equals the original, byte for byte.
  - **Blank lines (open question 7).** `:empty-lines n` (and `-before`/`-after`) counts the blank or whitespace-only lines already next to the insertion point and inserts only the missing ones. It never removes any. A new datetree heading is inserted without removing the whitespace before it. Here the boundary wins over Emacs: Org's `org-capture-empty-lines-before/after` and `org-datetree-insert-line` delete those bytes. Each golden that differs for this reason is listed in `KNOWN_DIFFS` (Task 7b).
  - **Newlines.** `expand` returns LF-only text (`\r\n` and a lone `\r` coming from `%i`, `%c` or `%x` become `\n`), and the panel's scratch editor is LF. `capture_place` converts every `\n` of the text to the document's newline. A new file uses `"\n"`.
- **Capture target kinds**, ported from Org's:
  - `file` (end of file; `:prepend` puts it at the top, after the preamble);
  - `file+headline <text>`: under the first heading whose title equals the text, as its last child, or its first with `:prepend`; if there is none, a new level-1 `* <text>` is created at the end of the file, in the same insert (Org's behaviour);
  - `file+olp <path…>`: the same by outline path, creating missing levels;
  - `file+datetree`: `* 2026`, `** 2026-11 November`, `*** 2026-11-21 Saturday` (Org 9.7's names, always English), the entry at the day's level + 1, `:prepend` as for headlines. Missing levels are created in date order, as Org does: a new day goes between the days before and after it, and a new year goes before a later year. They are not appended at the end;
  - `file+head <file-pattern> <head>`: the dailies case (an org-roam target, not core Org). The file name has `%<…>` expanded, and `${id}` in the head is replaced by `Ctx.new_id`.
    - A missing file is created from the head text plus the entry, inside the index root only and in an existing folder only. A missing folder is an error (`<folder>/ does not exist`); plan 7 never creates folders.
    - The expanded name must be relative, contain no `..`, end in `.org` and pass `org_index::is_indexed_path`.
    - Its parent, once canonicalised, must lie inside the canonical root, and the write guard applies.
    - Anything else is refused with `<name> is not a file in the org folder; nothing was captured`.
  - `file+regexp` and `function` targets are not supported (the template editor says so; nothing is evaluated).
- **Entry types:** `entry` (a heading), `item` (a list item, under the target heading's list or at the top of its body), `checkitem` (`- [ ] `), `plain` (the text as written). Level of an `entry` is the target's level + 1, or 1 at file level; the template's own stars are re-levelled by the same rule as plan 5's `insert_at`.
- **Placeholders.** `%?` caret position; `%i` the active selection's text when capture started, else empty; `%a` a link to where capture started (below); `%U` `[2026-11-21 Sat 14:03]`; `%u` `[2026-11-21 Sat]`; `%T` `<…14:03>`; `%t` `<…Sat>`; `%<fmt>` a strftime format with the clock; `%c` the system clipboard (never the kill ring, which differs from your Emacs's `%c`: your config avoids the slow powershell paste, and this app reads the clipboard directly); `%x` the same clipboard text; `%f`/`%F` the origin file's name or path; `%n` the user name; `%^{Prompt|default|choice|choice}` a prompt asked in the minibuffer before the panel opens (open question 8: plan 3's minibuffer for free text, completing-read for choices, both in the existing `Minibuffer > Input` context; prompts are asked in template order; `mb::quit` in one cancels the capture with `Capture cancelled`, writes nothing and shows no panel; `expand` then runs once with every answer known; the panel header shows the answers read-only); `%^g`/`%^G` prompt for tags; `%%` a percent sign; `%\1`…`%\9` the n-th `%^{}` answer again. **Never evaluated:** `%(sexp)`, `%[file]` and `%^t`-style date prompts show `Not supported in plan 7: <text>` in the panel and are left as typed text. Nothing is ever executed.
- **`%a`** is `[[file:<path>::*<Heading>]]` for the heading owning the caret at capture start (`[[id:<id>]]` when that heading has an `:ID:`), and `[[file:<path>]]` when the caret is outside any heading. `<path>` is written `~/…` when under `link_home` (plan 5), else absolute.
- **Panel and keys.**
  - `C-c c` asks the template's prompts, if any, in the minibuffer, then opens the panel without leaving the current tab or caret. The panel floats above the workspace. It holds a header (template name, target line, the prompt answers read-only), then a small editor over the expanded template text with the caret at `%?`.
  - In the panel's editor:
    - `C-c C-c` files it, `C-c C-k` cancels, and `C-c C-w` refiles it into a heading picked with plan 5's refile picker;
    - in every preset, the save keys (`M-s`/`C-x C-s`, `Ctrl+S`, `Cmd+S`, and M-x save) file it;
    - in the Windows and macOS presets, Escape cancels, asking first if the text is not what the template expanded to (a yes/no in the minibuffer).
    - The panel's buttons run the same commands.
  - **How the keys dispatch** (no new `OrgEditor` row, so `no_shadowing` holds):
    - The panel's root element has key context `CapturePanel`, around both the header and the editor. The capture editor inside it keeps key context `OrgEditor`, with a role field.
    - `editor::refile` checks the role and, when it is `Capture`, runs `capture::refile` through `Workspace::run_command`.
    - `C-c C-c` works the same way. Whichever command owns that key checks the role first: plan 6's `editor::ctrl_c_ctrl_c`, or, if plan 6 has not landed, a stub added by Task 8 that has only the capture arm. The stub row copies plan 6's row exactly: id, M-x name, and keys in all three presets.
    - `app::save` (`Workspace`) checks whether focus is inside the capture panel and, if so, runs `capture::finalize` and saves no tab.
    - `capture::abort` has its own rows in context `CapturePanel`. This context lies on the dispatch path between `OrgEditor` and `Workspace`, so its `escape` wins over `app::leave_zen` only inside the panel. It takes no key that an `OrgEditor` row binds.
  - Opening a second capture while one is open focuses the first (`A capture is already open`). Plan 7 has one panel at a time.
- **Where the captured text goes, and when the panel closes.** Filing is synchronous on the main thread for an open target and runs on `background_spawn` for a closed one, and the panel stays open and unchanged until the filing is confirmed. A refusal keeps the panel open with the text, and says why in the panel. The draft file is removed only after confirmation.
- **Refile from capture.** `C-c C-w` takes the expanded text (the heading, with its stars) and files it as a child or sibling per plan 5's `DestRef`. It goes through the same filing engine, so every capture write has one set of checks.
  - It does not use plan 5's two-file `move_heading`, because capture has no source file.
  - The `DestRef`'s `HeadingRef` decides the heading through its `Basis` and `heading_matching`, never by title (plan 5's rule).
  - It works for `entry` templates only. Any other kind echoes Org's ``Refiling from a capture buffer makes only sense for `entry'-type templates``.
  - It deliberately files straight into the destination. Org files into the template target first and refiles from there.
- **Drafts.** Every edit in an open panel is written (debounced 500 ms) through `AppData::write` as `capture-draft.json`, holding the template id, the prompt answers, the text, the origin file and caret, and `filing: Option<rel>`.
  - At `Filing`, before the preflight, the draft is written again *synchronously* with `filing: Some(target rel)`, so no keystroke is lost to the debounce. A refusal or failure writes it back with `filing: None`.
  - Opening the app with a draft present offers it: `Resume the unfinished capture?`. When the draft has `filing: Some(rel)`, the app may have died after the write, so the offer is `Resume the unfinished capture? It may already be in <file>`.
  - Cancelling or filing deletes the draft through the new `AppData::remove(name)` in `app_data.rs`, which follows `write`'s name rule. The gate allows `remove_file` only in that file.
  - A draft is plain app data, never a user file.
- **Undo.** A capture inserted into an open buffer is one undo step (`EditKind::Op`). A capture into a closed file has no undo; the way back is to delete the entry. A cancelled capture writes nothing.
- **Motion hooks (for plan 8).** Plan 7 builds none of the animation and defines no event type. It emits plan 8's `MotionEvent` (plan 8's Shared interfaces own it), and the elements involved have stable ids. The state always changes first and at once, before the event.
  - `CaptureOpened` fires once the panel is `Open`.
  - `CaptureFiled { file, heading_offset }` fires once the filing is confirmed: on disk, or in the buffer for a dirty target.
  - `CaptureAborted` fires on cancel.
  - `AgendaViewChanged { from, to }` carries `ViewId`'s string forms.
  - A state change from the agenda on an open file emits whatever `C-c C-t` emits there. A motion may only decorate a change that has already happened, so no animation delays a keystroke's effect (user's rule, requests section 2).
- **Not in plan 7:** `org-agenda-custom-commands` and a custom-views editor, the agenda's clock table and clock reports, habits, `org-agenda-follow-mode`, bulk actions (`B`), the diary, sticky agendas, `C-c C-s` / `C-c C-d` scheduling from the agenda (plan 6 gives the commands in a buffer; the agenda gets `S` and `D` later), capture templates edited in the settings page (they live in `settings.json`; the page shows them read-only), `file+regexp` and `function` targets, `%^t` prompts, week-number grids, and iCalendar. See "Notes for later plans".

## Global Constraints

Plans 1–5's constraints stay binding: CLAUDE.md "Rules", "Plan 2 rules", "Plan 3 rules", "Plan 4 (editing) rules" and "Plan 5 rules". Restated and added:

- **One door for user files.** A user file's bytes reach disk only through `org_store::save` (closed files) or an open tab's `save_file`. Plan 7 adds no file writer. App data (`settings.json`, `capture-draft.json`, fold memory) is written only through `AppData::write` and deleted only through `AppData::remove`, both in `app_data.rs`. The gate's fs-write grep is unchanged, and Task 15 proves it still passes.
- **Public types** derive `Debug, Clone, PartialEq, Eq` (CLAUDE.md), so no public type holds a closure.
- **Capture never loses text.** Text leaves the panel (and its draft) only after it is in the target buffer, or on disk through the door with its write confirmed. Every refusal (lock, pause, conflict, lossy, saving, a changed basis, an unwritable folder) leaves the panel open with the text intact.
- **Capture never writes the target's other bytes.** The result differs from the original only by the inserted text (a test compares bytes). A dirty open buffer is never saved by capture (open question 4's default).
- **The hash check is never skipped.** A closed target is loaded once, the insert computed from that load, and saved with `Expect::File(that load's disk)`. A change on disk in between is a conflict and nothing is written. A missing target file uses `Expect::Absent`.
- **Emacs locks and pauses.** A capture or a state change that would write a file with an Emacs lock, a conflict or lock pause, a pending deletion or a save in flight is refused before the first write. "Save anyway" never applies.
- **The heading changed is the one the row names.** Every agenda row carries a `HeadingRef` with its `Basis`, and a write whose basis no longer matches is refused. A target heading for capture is found by title in a document loaded or read live in the same step, never from a cached offset.
- **The agenda is read-only except its state change.** Building and filtering views reads the index only. Nothing in `org-index`'s agenda code writes.
- **Org's rules.** Line endings and the BOM are kept; a capture into a CRLF file takes CRLF; the point never sits before the BOM; no depth cap; the sibling rule. Dates use English day names as plan 4's `Stamp` does.
- **Nothing is executed.** Template text never runs code: no `%(…)`, no `%[…]`, no shell. A link in a captured text is only text.
- **Keys.**
  - Every new command is in `en-ext`'s tables for all three presets ("—" allowed), and the registry stays the only place for key strings.
  - New contexts are exactly `Agenda` (the agenda tab's list) and `CapturePanel` (the panel's root, around its header and its editor; it holds only the `capture::abort` rows). Task 15 adds both to CLAUDE.md's context list, together with plan 4's `FindBar > Input`, `TodoSelect` and `SettingsPage`, which are already in `en-ext`.
  - `no_conflicts`, `no_shadowing` and `no_prefix_clash` pass in every preset, with plan 6's rows included when plan 6 has landed. No Windows row begins with `ctrl-x` or `ctrl-c`. No plan-7 row uses `ctrl-alt-c`, which is plan 6's.
- **Per-keystroke work is unchanged.** Typing in the capture panel is as fast as in a tab. The agenda engine for a week over the corpus-sized index takes under 50 ms and runs on `background_spawn` when the index has more than `SYNC_MAX` (2,000) headings with planning data; the result is dropped if a newer request (a generation counter) finished first. Row views are virtualised.
- **Tests never write outside a tempdir.** Every writing line, every `create_dir_all` and every `set_permissions` line ends `// gate: allowed`. `EMACSNEXT_WRITE_GUARD=1` is read at run time. Tests and checks never touch `~/org` or the Windows Documents\org folder; the user's check uses the scratch root `~/emacsnext-scratch/check`.
- **Headless tests** use `#[gpui_kit::test]` and assert on state, rows, file bytes, events and echo text, never font metrics or pixels. Tests inject the clock (`set_clock`).
- **Every task:** test first (Expected: FAIL), implement, `tools/gate.sh` (Expected: `gate: passed`), commit. Task 15 runs `tools/gate.sh --full`.

## Review Focus

For the one Opus review of the branch (Task 15). Most likely to bite first.

1. **Capture never loses text and never writes other bytes.** Every refusal leaves the panel and the draft. A failed write after confirmation cannot half-file. A crash at any point leaves the text in the draft or in the file, and a draft that may already be filed says so.
   → Task 10a `refused_keeps_panel_and_text`, `capture_is_pure_insert`, `closed_write_fails_panel_stays`; Task 11a `draft_survives_crash`, `draft_deleted_only_after_filing`, `draft_flushed_at_filing`, `crash_after_write_offers_with_warning`.
2. **A dirty open target is never saved by capture.** The buffer gets one undo step and keeps its other edits unsaved. Saving from the panel never saves the tab underneath.
   → Task 10b `dirty_target_not_saved`, `dirty_target_one_undo_step`, `clean_open_target_saved`; Task 9b `save_in_panel_files_capture_not_tab`.
3. **No write without the check, and no door write to an open file.** This covers the hash check, the Emacs lock, a pause or a save in flight, a file opened between check and write, and a tab that loaded the old bytes during a door write.
   → Task 10a `closed_target_checks_hash`, `locked_target_refused`, `file_opened_during_filing`, `tab_loaded_old_bytes_conflicts_on_save`; Task 10b `open_file_never_door_written`; the gate grep.
4. **The row's heading is the one changed.** A stale agenda row after an edit above it, repeated titles, a file changed in Emacs.
   → Task 13a `stale_basis_refused`, `repeated_titles_right_heading`, `disk_changed_since_index_refused`.
5. **Org's date rules.** Warning days, `Sched. nx`, repeaters of all three kinds, DONE handling, week start, all as Emacs 30.2 does them. The goldens were made with the clock really pinned (the driver's self-check).
   → Task 4 `agenda_goldens_match_emacs`; Task 6 `repeat_goldens_match_emacs`.
6. **Capture placement and templates.** The missing heading is created in the one insert; datetree creation in date order; `:prepend`; `:empty-lines` padding without deletion; CRLF/BOM and newline normalisation; `%`-expansion; nothing evaluated.
   → Task 7a `no_sexp_evaluated`; Task 7b `capture_goldens_match_emacs` (with `KNOWN_DIFFS`), `crlf_capture_takes_crlf`, `crlf_initial_into_lf_target`, `bom_never_moved`.
7. **Repeater on DONE** shifts the right stamp and logs. → Task 6 goldens, Task 13b `repeating_task_done_from_agenda`.
8. **Keys per preset.** Role dispatch adds no row to `OrgEditor`; `capture::abort` lives in `CapturePanel`; Windows has no `ctrl-c`/`ctrl-x` prefix; `C-c a` and `C-c c` are free in all presets; no clash with plan 6's `ctrl-alt-c`.
   → Task 8 `capture_keys_per_preset`, `no_new_shadowing`, `windows_has_no_ctrl_x_or_ctrl_c_prefix`, `abort_rows_in_capture_panel_only`.
9. **Motion hooks exist and are state-first.** Every `MotionEvent` plan 7 emits fires after the state changed, with stable ids. → Task 9a `phase_events_after_state`, Task 12 `view_change_event`.

---

## Shared interfaces

### org-core (Tasks 1, 6, 7a, 7b; no GPUI, no dependencies)

```rust
// crates/org-core/src/timestamp.rs (Task 1)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date { pub year: i32, pub month: u8, pub day: u8 }          // civil date; weekday() is computed, never stored
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Unit { Hour, Day, Week, Month, Year }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Interval { pub n: u32, pub unit: Unit }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum RepeatKind { Cumulate, CatchUp, Restart }   // +  ++  .+
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Repeater { pub kind: RepeatKind, pub every: Interval, pub upto: Option<Interval> } // +1d/2d
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Warning { pub first_only: bool, pub by: Interval }                                     // -3d, --3d
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timestamp {
    pub active: bool, pub date: Date, pub time: Option<(u8, u8)>, pub end_time: Option<(u8, u8)>,
    pub end_date: Option<Date>,                       // a date range <a>--<b>
    pub repeater: Option<Repeater>, pub warning: Option<Warning>,
    pub range: std::ops::Range<usize>,                // byte range in the document
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Planning { pub scheduled: Option<Timestamp>, pub deadline: Option<Timestamp>, pub closed: Option<Timestamp> }
pub fn parse_timestamp(s: &str, at: usize) -> Option<Timestamp>;                 // s starts at a `<` or `[`; `at` is added to the range
pub fn timestamps_in(text: &str, from: usize) -> Vec<Timestamp>;                 // every active timestamp, sexp diary entries skipped
pub fn planning_of(doc: &Document, idx: usize) -> Planning;                      // the heading's planning line
impl Date { pub fn weekday(&self) -> u8; pub fn add_days(&self, n: i64) -> Date; pub fn days_between(&self, o: &Date) -> i64; pub fn add(&self, i: Interval) -> Date; }
// crates/org-core/src/repeat.rs (Task 6)
pub fn repeat_done(doc: &Document, idx: usize, now: Stamp, how: &TodoHow) -> Result<Option<OpResult>, OpError>; // None when the heading has no repeater
// crates/org-core/src/capture.rs (Task 7a: Ctx, prompts_of, expand, Expanded, Prompt; Task 7b: Target, Place, capture_place, new_file_text, CaptureError)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    File,
    Headline(String),
    Olp(Vec<String>),
    Datetree,
    Head { file_pattern: String, head: String },  // file name pattern with %<…>, text for a new file
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum EntryKind { Entry, Item, CheckItem, Plain }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place { pub target: Target, pub kind: EntryKind, pub prepend: bool, pub empty_lines_before: usize, pub empty_lines_after: usize }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError { NoSuchHeading(String), NotUnderHeading, FolderMissing(String), Unsupported(String) }
pub fn capture_place(doc: &Document, place: &Place, text: &str, today: Date) -> Result<OpResult, CaptureError>; // inserts only; `text` is LF-only and is converted to doc's newline; `doc` is the existing file text (empty doc for a new file)
pub fn new_file_text(head: &str, expanded_entry: &str, newline: &str) -> String;                                 // head + entry, for Target::Head on a missing file
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ctx { pub now: Stamp, pub initial: String, pub annotation: String, pub clipboard: String, pub file_name: String, pub file_path: String, pub user: String, pub answers: Vec<String>, pub new_id: String } // new_id: the id for `${id}`, made by the caller
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expanded { pub text: String, pub caret: usize, pub prompts: Vec<Prompt>, pub unsupported: Vec<String> } // LF-only text; `caret` = byte offset of %? in `text`, else text.len()
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt { pub label: String, pub default: String, pub choices: Vec<String>, pub tags: bool }
pub fn prompts_of(template: &str) -> Vec<Prompt>;                                                                // asked in the minibuffer before the panel opens
pub fn expand(template: &str, ctx: &Ctx) -> Expanded;                                                            // run once, with every answer in ctx.answers
```

### org-index (Tasks 2, 3, 5; no GPUI, no writes)

```rust
// crates/org-index/src/entry.rs (Task 2): HeadingEntry gains
pub priority: Option<char>, pub scheduled: Option<IxStamp>, pub deadline: Option<IxStamp>, pub closed: Option<IxStamp>,
pub plain_stamps: Vec<IxStamp>,       // active stamps in the heading's own text (open question 2); empty when the option is off
pub done: bool,                       // keyword is in the file's done set
// FileEntry gains
pub category: String, pub done_words: Vec<String>, pub todo_words: Vec<String>
// org-core has no serde, so the index keeps its own serialisable stamp:
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IxStamp { pub active: bool, pub date: (i32, u8, u8), pub time: Option<(u8, u8)>, pub end_time: Option<(u8, u8)>, pub end_date: Option<(i32, u8, u8)>,
    pub repeater: Option<(u8 /*0 + 1 ++ 2 .+*/, u32, u8 /*unit h d w m y*/)>, pub warning: Option<(bool /*first_only*/, u32, u8)>, pub offset: usize }
impl From<&Timestamp> for IxStamp; impl IxStamp { pub fn to_timestamp(&self) -> Timestamp; }
// crates/org-index/src/scan.rs: IndexOptions and Index gain `pub plain_stamps: bool`; file_entry(rel, text, size, mtime, defaults, plain_stamps)
// crates/org-index/src/cache.rs: the private `VERSION` rises by one (2 -> 3 on plan 5's branch); the header gains "plain_stamps"; a mismatch is read as no cache
// crates/org-index/src/source.rs (Task 2): the snapshot the agenda and the lists read, sendable to background_spawn
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceHeading { pub offset: usize, pub level: usize, pub olpath: Arc<[String]>, pub title: String, pub keyword: Option<String>, pub done: bool, pub priority: Option<char>,
    pub tags: Vec<String> /*inherited: parents + #+FILETAGS*/, pub scheduled: Option<IxStamp>, pub deadline: Option<IxStamp>, pub closed: Option<IxStamp>, pub plain_stamps: Vec<IxStamp> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile { pub rel: PathBuf, pub category: String, pub size: u64, pub mtime: (u64, u32), pub headings: Arc<[SourceHeading]>, pub planned: Arc<[usize]> /*indexes of headings with planning data or stamps*/ }
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgendaSource { pub files: Arc<BTreeMap<PathBuf, Arc<SourceFile>>>, pub planned: usize /*headings with planning data or stamps*/ }
impl AgendaSource { pub fn build(index: &Index) -> Self; pub fn with_file(&self, entry: &FileEntry) -> Self; pub fn without(&self, rel: &Path) -> Self; } // one file rebuilt per change
// crates/org-index/src/agenda.rs (Task 3)
#[derive(Debug, Clone, PartialEq, Eq)] pub enum Span { Day, Week, Fortnight, Month, Days(u32) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgendaSpec { pub start: Date, pub span: Span, pub warning_days: u32, pub week_start: u8, pub plain_stamps: bool, pub grid: Option<TimeGrid> }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct TimeGrid { pub hours: Vec<u16>, pub only_today: bool, pub require_timed: bool, pub fill: String, pub now_label: String }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum RowKind { Scheduled, Deadline, Timestamp, Overdue, Upcoming, Done }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgendaRow {
    pub key: RowKey, pub kind: RowKind, pub rel: PathBuf, pub offset: usize, pub olpath: Vec<String>,
    pub category: String, pub keyword: Option<String>, pub done: bool, pub priority: Option<char>, pub title: String, pub tags: Vec<String>,
    pub time: Option<(u8, u8)>, pub end_time: Option<(u8, u8)>, pub lead: String,   // "Sched. 3x:" "In 2 d.:" "2 d. ago:" "Deadline:" ""
}
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)] pub struct RowKey { pub rel: PathBuf, pub olpath: Vec<String>, pub nth: usize, pub date: Date, pub kind: u8 } // stable across rebuilds; nth disambiguates repeated titles
#[derive(Debug, Clone, PartialEq, Eq)] pub enum GridLine { Hour { at: u16 }, Now { at: (u8, u8) } }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct AgendaDay { pub date: Date, pub rows: Vec<AgendaRow>, pub grid: Vec<GridLine> }
pub fn build_agenda(src: &AgendaSource, files: &FileSet, spec: &AgendaSpec, today: Date, now: (u8, u8)) -> Vec<AgendaDay>;
#[derive(Debug, Clone, PartialEq, Eq, Default)] pub struct FileSet { pub include: Vec<PathBuf>, pub exclude: Vec<PathBuf> } // agenda_files / agenda_exclude, relative to the root; empty include = all
// crates/org-index/src/todo_list.rs (Task 5); every type here derives Debug, Clone, PartialEq, Eq
pub struct Filter { pub tags: Option<TagMatch>, pub keywords: Vec<String>, pub priority: Option<(char, char)>, pub text: String, pub only_todo: bool, pub include_done: bool }
pub fn parse_match(s: &str) -> Result<TagMatch, String>;                      // `+work-home`, `work|home`, `TODO="NEXT"`, `PRIORITY="A"`; Err is Org's wording
pub struct TodoRow { pub key: RowKey, pub rel: PathBuf, pub offset: usize, pub olpath: Vec<String>, pub category: String, pub keyword: String, pub priority: Option<char>, pub title: String, pub tags: Vec<String>, pub scheduled: Option<Date>, pub deadline: Option<Date> }
pub fn todo_list(src: &AgendaSource, files: &FileSet, f: &Filter) -> Vec<TodoRow>;   // sorted: priority-down, then category, then file order
pub fn match_list(src: &AgendaSource, files: &FileSet, m: &TagMatch) -> Vec<TodoRow>; // org-tags-view: any heading, done included (keyword may be empty)
pub fn filter_agenda(days: &[AgendaDay], f: &Filter) -> Vec<AgendaDay>;
```

### en-ext (Task 8)

```rust
// commands, new key contexts `Agenda` and `CapturePanel`; the key table is below
```

### en-editor (Task 9a)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Role { Normal, Capture }
impl OrgEditor {
    pub fn new_scratch(text: &str, caret: usize, defaults: &Defaults, cx: &mut Context<Self>) -> Self;  // Role::Capture; no path; never dirty-tracked against a file
    pub fn role(&self) -> Role;
}
```

### en-app (Tasks 9a–14)

Every public type below derives `Debug, Clone, PartialEq, Eq` (CLAUDE.md).

```rust
// crates/en-app/src/capture.rs (Task 9a)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureTemplate { pub key: String, pub name: String, pub entry: String /* entry|item|checkitem|plain */, pub target: TargetSpec, pub text: String,
    pub prepend: bool, pub empty_lines_before: usize, pub empty_lines_after: usize, pub immediate_finish: bool, pub jump_to_captured: bool }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetSpec { File { file: String }, Headline { file: String, headline: String }, Olp { file: String, path: Vec<String> }, Datetree { file: String }, Head { pattern: String, head: String } }  // `file` is relative to the index root
pub fn default_templates() -> Vec<CaptureTemplate>;                              // `t` Todo (the user's), `d` Daily
impl Workspace {
    pub fn capture_start(&mut self, key: Option<&str>, window: &mut Window, cx: &mut Context<Self>);   // None = capture_default, else the picker
    pub fn capture_phase(&self) -> CapturePhase;
    pub fn capture_filed_count(&self, rel: &Path) -> usize;                      // per-session count, for the sidebar badge hook
}
// crates/en-app/src/capture_file.rs (Tasks 10a, 10b)
#[derive(Debug, Clone, PartialEq, Eq)] pub enum FileOutcome { Filed { rel: PathBuf, saved: bool }, Refused(String), Failed(String) }
impl Workspace { pub fn capture_file(&mut self, text: String, place: Place, target: FileTarget, cx: &mut Context<Self>) -> Task<FileOutcome>; }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum FileTarget { Template(TargetSpec), Refile(DestRef) }
// crates/en-app/src/capture.rs (Task 9a): the panel's state (not an event type)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapturePhase { Closed, Opening, Open, Filing { target: FilingTarget }, Filed { target: FilingTarget }, Cancelled, Refused(String) }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct FilingTarget { pub rel: PathBuf, pub olpath: Vec<String>, pub sidebar_key: String }   // the sidebar row the capture flies to
// crates/en-app/src/motion/events.rs: plan 8's `MotionEvent`, owned by plan 8 (its Shared interfaces). Plan 7 adds no variant and no second type.
// If plan 8's Task 2 has not landed, Task 9a creates this file with plan 8's enum verbatim and `motion/mod.rs` with only `pub mod events;`,
// plus `impl EventEmitter<MotionEvent> for Workspace`. Plan 7 emits, from Workspace, after the state changed:
//   CaptureOpened                                  -- capture_phase() is Open
//   CaptureFiled { file: <absolute path>, heading_offset: <offset of the heading the entry went under, in the text after the insert; None at file level> }
//                                                  -- the filing is confirmed: on disk, or in the buffer for a dirty target
//   CaptureAborted                                 -- cancelled (C-c C-k, Escape, the button, or mb::quit in a prompt)
//   AgendaViewChanged { from: String, to: String } -- ViewId::as_string(): "agenda:<yyyy-mm-dd>:<span>", "todo", "match:<m>"
//   (an agenda state change on an open file emits what C-c C-t emits there; nothing for a closed file)
#[derive(Debug, Clone, PartialEq, Eq)] pub enum ViewId { Agenda { start: Date, span: Span }, Todo, Match(String) }
impl ViewId { pub fn as_string(&self) -> String; }
// Stable element ids: `capture-panel`, `capture-header`, `capture-target`, `capture-editor`, `agenda-tab`, `agenda-day:<yyyy-mm-dd>`, `agenda-row:<RowKey as string>`, `todo-row:<RowKey as string>`.
// crates/en-app/src/agenda_view.rs (Task 12) and agenda_actions.rs (Tasks 13a, 13b)
impl Workspace {
    pub fn open_agenda(&mut self, view: ViewId, window: &mut Window, cx: &mut Context<Self>);   // C-c a a / t / m
    pub fn agenda_state(&self, cx: &App) -> Option<AgendaState>;               // days, rows, view, filter, selected row
    pub fn agenda_jump(&mut self, key: &RowKey, window: &mut Window, cx: &mut Context<Self>);
    pub fn agenda_todo(&mut self, key: &RowKey, how: TodoHow, cx: &mut Context<Self>) -> Task<AgendaOutcome>;
}
#[derive(Debug, Clone, PartialEq, Eq)] pub enum AgendaOutcome { Changed, Refused(String), Failed(String) }
// crates/en-app/src/app_data.rs (Task 11a): AppData gains
pub fn remove(&self, name: &str) -> std::io::Result<()>;   // same name rule as write; a missing file is Ok
```

### Messages (exact text)

| When | Text |
|---|---|
| a capture is open | `A capture is already open` |
| unsupported template text | `Not supported in plan 7: <text>` |
| filed | `Captured to <file name>` · `Captured to <file name> under <heading>` |
| filed into a dirty buffer | `Captured to <file name> (unsaved: the file has other changes)` |
| cancelled | `Capture cancelled` |
| lock / pause / lossy / saving | `<name> is being edited in Emacs; nothing was captured` · `<name> has unresolved changes on disk; nothing was captured` · `<name> is not UTF-8 and is read-only; nothing was captured` · `<name> is being saved; try again` |
| basis / disk changed | `<name> changed on disk; nothing was captured` |
| folder missing | `<folder>/ does not exist; nothing was captured` |
| target file missing (not `Head`) | `<name> does not exist; nothing was captured` |
| agenda: stale row | `The outline changed; nothing was changed` · `<name> changed on disk; nothing was changed` |
| agenda: state | the same echoes as `C-c C-t` (plan 4's `Keyword-Set`, repeater message) |
| agenda: no row | `No agenda item here` |
| agenda: empty | `Nothing scheduled` (week) · `No TODO entries` (list) |
| match syntax | Org's wording from the goldens |
| draft | `Resume the unfinished capture?` · (draft written at `Filing`) `Resume the unfinished capture? It may already be in <file>` |
| `Head` name outside the folder | `<name> is not a file in the org folder; nothing was captured` |
### The key tables (Task 8; "—" = no row in that preset; several keys = several rows, the first is the label)

**Workspace commands (context `Workspace`, `in_mx: true`):**

| id | M-x name | Emacs | Windows | macOS | menu |
|---|---|---|---|---|---|
| `app::agenda` | `org-agenda` | `ctrl-c a` | `ctrl-shift-a` | `ctrl-cmd-a` | Go/30 `Agenda` |
| `app::agenda_week` | `org-agenda-list` | — | — | — | — |
| `app::todo_list` | `org-todo-list` | — | — | — | Go/32 `All TODOs` |
| `app::tags_view` | `org-tags-view` | — | — | — | — |
| `app::capture` | `org-capture` | `ctrl-c c` | `ctrl-shift-c` | `ctrl-cmd-c` | File/20 `Capture…` +sep |
| `app::capture_select` | `org-capture-select` | — | — | — | — |

`C-c a` opens the agenda dispatcher in the minibuffer (completing-read of `a` Agenda, `t` All TODOs, `m` Match) as Org's does, except that the user's config skips it: setting `agenda_default` is `"a"`, so `C-c a` runs the week agenda at once (`org-agenda nil "a"`); empty shows the dispatcher.

**Capture commands (also M-x, `in_mx: true`, `enabled: CaptureOpen`):**

| id | M-x name | how it is reached (Emacs / Windows / macOS) |
|---|---|---|
| `capture::finalize` | `org-capture-finalize` | no row of its own. It is reached through `app::save`'s role check (`alt-s`, `ctrl-x ctrl-s` / `ctrl-s` / `cmd-s`, and M-x save, whenever focus is inside the panel) and through the capture arm of `editor::ctrl_c_ctrl_c` (`ctrl-c ctrl-c` / plan 6's `ctrl-alt-c` / `ctrl-c ctrl-c`) |
| `capture::refile` | `org-capture-refile` | no row of its own. It is reached through the capture arm of plan 5's `editor::refile` (`ctrl-c ctrl-w` / `ctrl-shift-r` / `ctrl-c ctrl-w`) |
| `capture::abort` | `org-capture-kill` | rows in context `CapturePanel`: `ctrl-c ctrl-k` / `escape` / `escape`, `ctrl-c ctrl-k` |

No row is added to `OrgEditor`, and there is no `editor::capture_abort`. `CapturePanel` lies between `OrgEditor` and `Workspace` on the dispatch path, so its Windows/macOS `escape` takes precedence over `app::leave_zen` only while focus is in the panel.

**Agenda tab keys (context `Agenda`; single keys, same in all presets except that the Windows preset also gets arrow-key moves):**
`enter`/`tab` jump (`agenda::jump`, `agenda::jump_other`), `t` state (`agenda::todo`), `f`/`b` forward/back by the span, `.` today, `d` `w` `m` day/week/month span, `r` refresh, `/` filter (minibuffer), `\` clear filter, `n`/`p` or arrows next/previous row, `q` close the tab. There is no `escape` row, so Escape still reaches `app::leave_zen`.

Menus after Task 8: File gains `Capture…` after `Open Folder…`; Go gains `Agenda` and `All TODOs`. Labels come from `key_label`.

---

## File map

| File | Role | Task |
|---|---|---|
| `crates/org-core/src/{timestamp.rs, lib.rs}`, `tests/timestamp.rs` | timestamps and planning | 1 |
| `crates/org-index/src/{entry.rs, scan.rs, cache.rs, source.rs (new), lib.rs}`, `tests/entry_agenda.rs`; the en-app `file_entry` callers | planning data in the index; `IxStamp`; `AgendaSource`; cache version and `plain_stamps` header | 2 |
| `crates/org-index/src/agenda.rs`, `tests/agenda.rs` | the agenda engine | 3 |
| `tools/org-golden-clock.el` (shared clock pin and self-check), `tools/org-golden-agenda.{sh,el}`, `crates/org-index/tests/golden/agenda/*`, `tests/agenda_golden.rs` | Emacs goldens for the agenda | 4 |
| `crates/org-index/src/todo_list.rs`, `tests/todo_list.rs` | global list and match filter | 5 |
| `crates/org-core/src/{repeat.rs, ops/todo.rs}`, `tools/org-golden-repeat.{sh,el}`, `tests/golden/repeat/*`, `tests/repeat.rs`; `crates/en-app/src/todo_ui.rs`, `crates/en-app/tests/todo.rs` (`repeater_message`) | repeating DONE | 6 |
| `crates/org-core/src/capture.rs` (expansion), `tests/capture_expand.rs` | templates and placeholders | 7a |
| `crates/org-core/src/capture.rs` (placement), `tools/org-golden-capture.{sh,el}`, `tests/golden/capture/*`, `tests/capture.rs` | placement, checked against Emacs | 7b |
| `crates/en-ext/src/lib.rs`, `tests/keys.rs`; `crates/en-editor/src/actions.rs`; `crates/en-app/src/commands.rs` | keys, commands, menus | 8 |
| `crates/en-editor/src/{editor.rs, role.rs (new)}`, `crates/en-app/src/{capture.rs (new), motion/{mod,events}.rs (new unless plan 8 landed), settings.rs, workspace.rs}`, `tests/capture.rs` | role, templates, panel state, phases, events | 9a |
| `crates/en-app/src/{capture.rs, capture_panel.rs (new), minibuffer.rs, workspace.rs}`, `tests/capture_panel.rs` | panel view, picker, prompts, key dispatch | 9b |
| `crates/en-app/src/capture_file.rs (new)`, `tests/capture_file.rs` | the filing engine: closed and new files | 10a |
| `crates/en-app/src/capture_file.rs`, `tests/capture_dirty.rs` | the filing engine: open buffers | 10b |
| `crates/en-app/src/{capture_draft.rs (new), app_data.rs (remove)}`, `tests/capture_draft.rs` | drafts | 11a |
| `crates/en-app/src/{capture.rs, refile_ui.rs}`, `tests/capture_refile.rs` | `C-c C-w` from capture, cancel confirmation | 11b |
| `crates/en-app/src/{agenda_view.rs (new), workspace.rs, tab_strip.rs}`, `tests/agenda_view.rs` | the Agenda tab | 12 |
| `crates/en-app/src/agenda_actions.rs (new)`, `tests/agenda_actions.rs` | jump; state change in a closed file; refusals | 13a |
| `crates/en-app/src/agenda_actions.rs`, `tests/agenda_actions_open.rs` | state change in an open file; parity with `C-c C-t`; repeater | 13b |
| `crates/en-app/src/{agenda_view.rs, minibuffer.rs}`, `tests/agenda_filter.rs` | filters, global list, dispatcher | 14 |
| `docs/perf.md`, `CLAUDE.md`, `docs/superpowers/plans/2026-11-17-emacsnext-roadmap.md` | timings, plan 7 rules, roadmap row | 15 |

---

## Part A — core and index (no GPUI)

### Task 1: org-core — timestamps and planning

**Files:**
- Create: `crates/org-core/src/timestamp.rs`, `crates/org-core/tests/timestamp.rs`
- Modify: `crates/org-core/src/lib.rs`

**Interfaces:**
- Consumes: plan 1's `Document`, `Outline` and `Headline.planning`.
- Produces: `Date`, `Timestamp`, `Planning`, `Repeater`, `Warning`, `parse_timestamp`, `timestamps_in`, `planning_of` (Shared interfaces). Pure; byte ranges refer to the document.

- [ ] **Step 1: Write the failing tests.**
  - `parse_basic`: `<2026-11-21 Sat>`, `[2026-11-21 Sat 14:03]`, `<2026-11-21 Sat 10:00-11:30>`, `<2026-11-21 Sat>--<2026-11-23 Mon>`, each with the right fields and byte range.
  - `parse_repeater_and_warning`: `<2026-11-21 Sat +1w>`, `.+2d`, `++1m`, `+1d/3d`, `-3d`, `--3d`, `+1w -2d`, in both orders.
  - `parse_rejects`: `<2026-13-40>`, `<foo>`, `<%%(diary-float 11 4 2)>` (a sexp is skipped by `timestamps_in`, never parsed), an unclosed `<2026-11-21`.
  - `planning_line`: `SCHEDULED: <…> DEADLINE: <…> CLOSED: […]` in any order and with any one missing.
  - `weekday_and_arithmetic`: weekday of known dates (2026-11-21 is Saturday; 2024-02-29), `add_days` across month, year and leap boundaries, `add` for months clamps to the month's last day as Org does (check against Emacs by hand: `<2026-01-31 +1m>` becomes Feb 28).
  - `timestamps_in_skips_code`: stamps inside `#+begin_src` blocks and `#+begin_example` are not collected; those inside a `:PROPERTIES:` drawer are.
  - `crlf_and_bom_offsets`: ranges stay exact in a CRLF file with a BOM.
- [ ] **Step 2:** Run `cargo test -p org-core --test timestamp`. Expected: FAIL.
- [ ] **Step 3:** Implement. Own civil-date math (days from civil), no dependency, no time zone.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): org timestamps, repeaters, warnings and planning lines`.

### Task 2: org-index — planning, priority and done state in the index

**Files:**
- Create: `crates/org-index/tests/entry_agenda.rs`
- Create: `crates/org-index/src/source.rs`
- Modify: `crates/org-index/src/{entry.rs, scan.rs, cache.rs, lib.rs}`, `crates/en-app/src/settings.rs` (`agenda_plain_timestamps`), every en-app caller of `org_index::file_entry` and of `IndexOptions { .. }` (grep; `workspace.rs` `start_index` and the buffer-refresh path), `docs/perf.md`

**Interfaces:**
- Consumes: Task 1's `planning_of` and `timestamps_in`; plan 1's `file_entry`.
- Produces:
  - the new `HeadingEntry`/`FileEntry` fields, `IxStamp`, `AgendaSource`/`SourceFile`/`SourceHeading` (Shared interfaces);
  - `IndexOptions.plain_stamps`/`Index.plain_stamps`, and `file_entry(.., plain_stamps)`;
  - cache.rs's `VERSION` up by one, and a `"plain_stamps"` field in the cache header.

  The workspace keeps one `AgendaSource`, rebuilt in `index_done` and updated per file wherever `set_entry`/`update_file` runs. The per-file `SourceFile`, with its inherited tags, is built in the same background task that computes that file's `file_entry`; the main thread only swaps the `Arc`. This keeps the 2 s buffer refresh of a large journal off the UI thread.

- [ ] **Step 1: Write the failing tests.**
  - `entry_has_planning`: a heading with SCHEDULED, DEADLINE and CLOSED has all three; one without has none.
  - `entry_priority_and_done`: `* TODO [#A] x` gives `priority Some('A')`, `done false`; `* DONE y` gives `done true`; with `#+TODO: TODO NEXT | DONE CANCELLED`, `CANCELLED` is done and `NEXT` is not.
  - `entry_category`: `#+CATEGORY: home` wins over the file name; no line gives the file name without `.org`.
  - `plain_stamps_found_in_section_only`:
    - a stamp in the title and one in the body belong to that heading;
    - one under a child heading belongs to the child;
    - stamps on the planning line are not plain stamps;
    - none are collected when the option is off.

    Whether a stamp in a source block or a property drawer counts is provisional here. Task 4's golden decides, and this test follows it.
  - `old_cache_rebuilt`: a cache written with the previous version is not read (the index does a full scan, no error).
  - `plain_stamps_toggle_rebuilds`: a cache written with `plain_stamps: false` and opened with `true` is not reused. The entries of unchanged files then hold their stamps. The reverse direction also rebuilds.
  - `entry_round_trips_cache`: write and read a cache (in a tempdir, `// gate: allowed`); entries equal.
  - `source_tracks_index`: `AgendaSource::build` holds every heading with inherited tags. `with_file` after one file's edit changes only that file's `Arc`; the other files' `Arc`s are pointer-equal.
  - `index_time_budget` (`#[ignore]`, run by `gate.sh --full` like plan 4's budgets): on the corpus-sized fixture (plan 1's generator), a full scan with `plain_stamps` is within 10% of a scan without it. The test prints both times. The assertion allows 25% to avoid flakes, and the task report states the measured number. If it is over 10%, the setting's default becomes `false` (open question 2) and the report says so.
- [ ] **Step 2:** Run `cargo test -p org-index --test entry_agenda`. Expected: FAIL.
- [ ] **Step 3:** Implement. Dates are stored as `IxStamp` (org-core has no serde). Heading entries stay in file order.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(index): planning dates, priority, done state and category per heading`.

### Task 3: org-index — the agenda engine

**Files:**
- Create: `crates/org-index/src/agenda.rs`, `crates/org-index/tests/agenda.rs`
- Modify: `crates/org-index/src/lib.rs`

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces: `build_agenda` and its types (Shared interfaces). Pure and deterministic: `today` and `now` are arguments.

- [ ] **Step 1: Write the failing tests.** Fixtures are `FileEntry` values built from small Org strings; today is 2026-11-21 (Saturday) unless said.
  - `scheduled_on_its_day`: one SCHEDULED heading appears on its date and nowhere else in a week.
  - `scheduled_past_shows_today`: scheduled 3 days ago, not done: a row on today, lead `Sched. 3x:`; scheduled in the past and DONE: no row on today.
  - `deadline_warning_default`: a deadline in 3 days, with the default 14, gives a row on today with `In   3 d.:` and one on its own day with `Deadline:`. The days between have no row. A deadline in 20 days shows nothing until it is within 14.
  - `deadline_warning_own`: `<… -3d>` shows only the last 3 days.
  - `deadline_overdue`: 2 days ago, not done: today shows `2 d. ago:`; done: nothing.
  - `repeater_expands`: `<2026-11-14 Sat +1w>` shows on 11-21 and 11-28 within a two-week view; `++1w` and `.+1w` as the goldens say in Task 4 (this test covers the shape, the goldens the exact dates).
  - `timed_rows_sort_first`: a 10:00 row sorts before an untimed priority-A row; a range keeps both times.
  - `priority_then_category`: `[#A]` before `[#B]` before none, then category.
  - `week_starts_monday`: a Wednesday `today` with `Span::Week` starts on the Monday before; `Span::Days(3)` starts on today.
  - `grid_only_when_timed_today`: the time grid appears on today only when it has a timed row, with hour lines and a `Now` line placed by `now`.
  - `plain_stamps_rows`: a heading with a bare active stamp in its body gives a `Timestamp` row on that day; one with SCHEDULED too gives both (Org's rows are separate).
  - `row_keys_stable_and_distinct`: two headings with the same title in one file get distinct `RowKey.nth`; a rebuild after an unrelated edit above keeps the keys of the unchanged rows.
  - `month_end_and_year_end`: spans crossing months and years.
- [ ] **Step 2:** Run `cargo test -p org-index --test agenda`. Expected: FAIL.
- [ ] **Step 3:** Implement over `AgendaSource` (Task 2). Only headings with planning data or stamps are visited. Each `SourceFile` keeps the indexes of those headings, built when the file's `Arc` is built, so a week over the corpus is a small pass. `FileSet` applies `agenda_files`/`agenda_exclude`.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(index): the agenda engine (scheduled, deadlines, repeaters, overdue, time grid)`.

### Task 4: Emacs goldens for the agenda

**Files:**
- Create: `tools/org-golden-agenda.sh`, `tools/org-golden-agenda.el`, `crates/org-index/tests/golden/agenda/*`, `crates/org-index/tests/agenda_golden.rs`
- Modify: `crates/org-index/src/agenda.rs` (only where a golden disagrees)

**Interfaces:**
- Consumes: Task 3; `/usr/bin/emacs` 30.2 with Org 9.7.11.
- Produces: committed golden files, one per case, in a plain format (`date<TAB>kind<TAB>lead<TAB>keyword<TAB>title<TAB>time`, lead with trailing spaces trimmed), and a test that compares the engine's output to them. The driver sets `org-agenda-files` to the case's input, plus `org-agenda-span` and `org-agenda-start-on-weekday 1`, and extracts the rows from `org-agenda-list`'s buffer by text properties (`org-hd-marker`, `type`).
- **The clock pin and the hygiene** are shared by all three plan-7 drivers (agenda, repeat and capture). Put them in `tools/org-golden-clock.el`, which each driver loads.
  - **Hygiene,** as plan 4's `tools/org-golden.el`: `/usr/bin/emacs --batch -Q`; a temp `HOME` and `XDG_CACHE_HOME`; `create-lockfiles`, `make-backup-files` and `auto-save-default` nil; `</dev/null`; `timeout 60`; `LC_ALL=C`; `system-time-locale "C"`.
  - **The pin.** Advising `current-time` alone is not enough. Checked on this machine: `org-today` calls `time-since`, which calls the C primitive `time-subtract` with a nil time, and that reads the C clock. `format-time-string` with a nil time also ignores the advice. So the pin is:
    - `:override` advice on `current-time` and `org-today`;
    - `:filter-args` advice that replaces a nil time argument with the fixed instant on `format-time-string`, `decode-time`, `time-subtract`, `time-less-p`, `time-convert` and `float-time`.
  - **The self-check.** This Emacs is native-comp, and a natively compiled caller can bypass advice on a C primitive, so the check tests the calls Org makes rather than trusting the advice.
    - Before any case, pin 2001-01-01 10:00 and assert:
      - `(org-today)`;
      - `(format-time-string "%F %R")`;
      - `(decode-time)`;
      - `(time-less-p nil <fixed + 1 s>)` is `t` and `(time-less-p nil <fixed - 1 s>)` is nil;
      - `(float-time (time-subtract nil <fixed>))` is 0.
    - Then pin 2026-11-21 14:03 and assert the same again.
    - Exit non-zero on any mismatch.
    - The first date matters: 2026-11-21 is also the day this plan was written, so an unpinned run made that day would look right.
    - If a primitive cannot be pinned, the cases that depend on it are listed in the task report and left out of the goldens.
  - **Prompts.** `y-or-n-p` is bound to return `t` (Org asks after 10 repeater shifts).

- [ ] **Step 1:** Write the driver and the inputs, about 26 cases:
  - scheduled: plain scheduled; overdue;
  - deadlines: default warning; own warning; first-only warning;
  - done items;
  - repeaters: `+`, `++` and `.+` on past and future dates, with and without `/` limits;
  - times: a timed range; a date-range stamp;
  - priorities;
  - plain stamps: an active stamp in the body; one in a `#+begin_src` block; one in a `:PROPERTIES:` drawer;
  - a CRLF input.

  Run it once to make the goldens.
- [ ] **Step 2: Write the failing test** `agenda_goldens_match_emacs` (reads the committed goldens only; the gate never needs Emacs). Expected: FAIL until the engine matches.
- [ ] **Step 3:** Fix the engine where Emacs disagrees. Where a rule in "Builder's calls" is wrong, Emacs wins and the task report says so (and the plan's text is corrected in the commit).
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `test(index): Emacs-checked agenda goldens`.

### Task 5: org-index — the global TODO list and the match filter

**Files:**
- Create: `crates/org-index/src/todo_list.rs`, `crates/org-index/tests/todo_list.rs`
- Modify: `crates/org-index/src/lib.rs`

**Interfaces:**
- Consumes: Tasks 2 and 3.
- Produces: `parse_match`, `todo_list`, `filter_agenda`, `Filter`, `TodoRow` (Shared interfaces).

- [ ] **Step 1: Write the failing tests.**
  - `list_all_todos`: three files with TODO, NEXT and DONE headings: the list has the active ones, in priority-down, category, file order; `include_done` adds DONE.
  - `filter_by_tag_inherited`: a child inherits its parent's tag and the `#+FILETAGS`; `+work` finds it, `-work` excludes it.
  - `match_syntax`: `+work-home`, `work|home`, `work&urgent`, `TODO="NEXT"`, `PRIORITY="A"`, `work+TODO="TODO"`; a bad string (`+`, `TODO=`) is an `Err` with the text Task 5's golden gives.
  - `match_matches_org`: for each match string over a small input, the headings found equal Emacs's `org-map-entries` result. The goldens are made by `tools/org-golden-agenda.el` in `--match` mode, with the same clock pin and hygiene, and are committed.
  - `filter_text_and_keyword`: case-insensitive substring on the title; a keyword list.
  - `filter_agenda_keeps_days`: rows removed, empty days kept (a day header stays, as Org's does).
  - `done_flag_per_file`: `CANCELLED` is done only in a file whose `#+TODO` says so.
- [ ] **Step 2:** Run `cargo test -p org-index --test todo_list`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(index): the global TODO list and Org's tag/property match`.

### Task 6: org-core — a repeating task marked DONE

**Files:**
- Create: `crates/org-core/src/repeat.rs`, `tools/org-golden-repeat.{sh,el}`, `crates/org-core/tests/golden/repeat/*`, `crates/org-core/tests/repeat.rs`
- Modify:
  - `crates/org-core/src/ops/todo.rs`: `set_todo` calls `repeat_done` when the new state is done and the heading has a repeater. `set_todo`, `log_plan` and `has_repeater` live in this file, not in `todo_log.rs`.
  - `crates/org-core/src/lib.rs`.
  - `crates/en-app/src/todo_ui.rs`: the `has_repeater` branch and `REPEATER_MESSAGE` now give Org's `Entry repeats: …` text from the golden.
  - `crates/en-app/tests/todo.rs`: plan 4's `repeater_message` test is updated to the new behaviour, with the shifted stamp, the state back to TODO and the new echo. This is a deliberate change to a plan 4 test, and the report says so.
- The driver loads `tools/org-golden-clock.el` (Task 4).

**Interfaces:**
- Consumes: Task 1; plan 4's `set_todo`, `log_plan`, `has_repeater`, `TodoHow`.
- Produces: `repeat_done` (Shared interfaces). Plan 4's `C-c C-t` and Task 13a/13b's agenda `t` both reach it through `set_todo`, so there is one behaviour.

- [ ] **Step 1: Write the failing tests** (the clock is 2026-11-21 14:03, a Saturday):
  - `repeat_cumulate`: `* TODO x` with `SCHEDULED: <2026-11-14 Sat +1w>` is marked DONE. Afterwards:
    - the stamp is `SCHEDULED: <2026-11-21 Sat +1w>`: a plain `+` shifts exactly once;
    - the state is back to the head of the sequence (`TODO`), and there is no CLOSED line;
    - a log item exists in plan 4's padded form (`- State "DONE"       from "TODO"       [2026-11-21 Sat 14:03]`);
    - `:LAST_REPEAT: [2026-11-21 Sat 14:03]` is in the properties drawer, which is created if missing.
  - `repeat_org_rules`, each checked by a golden:
    - `NEXT` in `TODO NEXT | DONE` returns to `TODO`;
    - a `:REPEAT_TO_STATE:` property is honoured;
    - a SCHEDULED without a repeater next to a repeating DEADLINE is removed (Org does this);
    - a repeating plain stamp in the body is shifted too;
    - a `++` stamp more than 10 intervals behind shifts with no prompt (Org asks `y-or-n-p` there, and the driver answers yes).
  - `repeat_catch_up` (`++`) lands on the first future date; `repeat_restart` (`.+`) shifts from today.
  - `repeat_deadline_and_both`: DEADLINE only, SCHEDULED and DEADLINE both shifted by the same rule.
  - `repeat_time_and_range`: a time of day and a time range are kept.
  - `repeat_hour_unit`: `+4h` shifts by hours.
  - `repeat_with_limit`: `+1d/3d` is read; the limit is not applied (Org does not either).
  - `no_repeater_unchanged`: the plan 4 behaviour (CLOSED added) stays byte for byte; plan 4's goldens still pass.
  - `repeat_is_one_op`: one `OpResult`; applying it and then undoing in a buffer is one step (editor test in en-editor's existing harness).
  - `repeat_goldens_match_emacs`: the committed goldens for about 18 inputs match.
- [ ] **Step 2:** Run `cargo test -p org-core --test repeat`. Expected: FAIL.
- [ ] **Step 3:** Implement. Plan 4's repeater message stays; it now describes what happened (`DONE state set; the task repeats`; the golden's Org text decides the exact words).
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): marking a repeating task done shifts it, as Org does`.

### Task 7a: org-core — capture templates: prompts and expansion

**Files:**
- Create: `crates/org-core/src/capture.rs` (the expansion half), `crates/org-core/tests/capture_expand.rs`
- Modify: `crates/org-core/src/lib.rs`

**Interfaces:**
- Consumes: Task 1; plan 4's `Stamp`.
- Produces: `Ctx`, `prompts_of`, `expand`, `Expanded`, `Prompt` (Shared interfaces). `Ctx.new_id` is a string the caller makes, so org-core needs no `uuid` or `getrandom`. Task 9a makes the id. It uses `uuid`/`getrandom` only if one is already in `Cargo.lock`; otherwise it formats a v4-shaped UUID from blake3 over the clock, the pid and a counter.

- [ ] **Step 1: Write the failing tests** (`tests/capture_expand.rs`):
  - `expand_basics`: `%?`, `%U`, `%u`, `%T`, `%t`, `%<%H:%M>`, `%i`, `%a`, `%f`, `%F`, `%n`, `%%`.
  - `expand_user_template`: `"* %?%i\n"` with `i` empty gives `* \n`, with the caret after the star and space.
  - `prompts_then_expand`:
    - `prompts_of("%^{Who|me|you|them} %\1")` yields one `Prompt` with default `me` and the choices;
    - `expand` with `answers: ["you"]` gives `you you`.
  - `expand_tags_prompt` (`%^g`).
  - `no_sexp_evaluated`: `%(shell-command "touch x")` is returned as text in `unsupported`, and the text keeps it as typed. Nothing runs.
  - `expand_clipboard`.
  - `expand_is_lf_only`: `%i` and `%c` holding `a\r\nb\rc` give `a\nb\nc`.
  - `head_id_replaced`: `${id}` in a `Head` head text becomes `Ctx.new_id`, and `%<%Y-%m-%d>` uses `now`.
- [ ] **Step 2:** Run `cargo test -p org-core --test capture_expand`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): capture template expansion (nothing is evaluated)`.

### Task 7b: org-core — capture placement, checked against Emacs

**Files:**
- Modify: `crates/org-core/src/capture.rs` (the placement half), `crates/org-core/src/lib.rs`
- Create: `tools/org-golden-capture.{sh,el}` (loads `tools/org-golden-clock.el` from Task 4), `crates/org-core/tests/golden/capture/*`, `crates/org-core/tests/capture.rs`

**Interfaces:**
- Consumes: Tasks 1 and 7a; plan 5's `insert_at` helpers and `Dest` where they fit.
- Produces: `Target`, `Place`, `capture_place`, `new_file_text`, `CaptureError` (Shared interfaces).

- [ ] **Step 1: Write the failing tests.**
  - Placement, each on a small `Document`:
    - file targets: `file_end`, `file_prepend`;
    - headline targets: `headline_last_child`, `headline_prepend`;
    - `headline_missing_is_created`: a new `* INBOX` plus the entry, in one splice;
    - `headline_any_level`: INBOX at level 2, and `* TODO INBOX :tag:`, both match; case follows the golden;
    - `olp_creates_levels`;
    - datetree: `datetree_creates_year_month_day`, `datetree_reuses_day`, `datetree_in_date_order` (a day between two days, a year before a later year);
    - entry kinds: `item_under_heading`, `checkitem`, `plain`;
    - `empty_lines_pad_only`: the user's `:empty-lines 1` gives one blank line before and one after. Where one blank line is already there, nothing is added. Where two or more, or a whitespace-only line, are there, they are kept and nothing is removed;
    - `entry_relevelled`: a `* x` template under a level-2 heading becomes level 3;
    - `no_depth_cap`.
  - `capture_is_pure_insert`: for every case above, removing the inserted bytes from the result gives the original, byte for byte.
  - Line endings and edge files:
    - `crlf_capture_takes_crlf`, `lf_text_into_crlf_target`, `crlf_initial_into_lf_target` (no `\r\r\n`, no lone `\r`);
    - `bom_never_moved`, `final_newline_added_when_missing`, `empty_file_target`;
    - `new_file_head`: `new_file_text` for the dailies head gives `:PROPERTIES:\n:ID:       <id>\n:END:\n#+title: 2026-11-21\n\n* 14:03 text\n`.
  - `capture_goldens_match_emacs`. The driver runs `org-capture` with the template, the fixed clock and the hygiene of Task 4, finalizes, saves the target buffer in its temp dir, and commits the result. Ours must equal it, except for the cases listed in `KNOWN_DIFFS`.
    - Cases:
      - the user's `t` template into a file without `INBOX`; into one with INBOX at the end, in the middle, and with a following sibling; and into one with a level-2 `INBOX`;
      - `:prepend`, and `:empty-lines 0/1/2`, each next to zero, one and two existing blank lines;
      - datetree on a new and an existing year, and a day between days;
      - `item`, `checkitem` and `plain` into a heading with and without a list.
    - **`KNOWN_DIFFS` (open question 7).** These are the cases where Emacs deleted blank or whitespace-only lines (`:empty-lines` normalising, datetree's `delete-region`). Each has a comment, and the test asserts that our result is a pure insert and equals Emacs's once every blank or whitespace-only line is dropped from both.
    - **The dailies template is not an Emacs golden.** `file+head` is org-roam's, and `-Q` loads no packages. The existing-file case is the same insert as a `file` target at the end, and is goldened as an Org `file` target. The new-file case is a hand-written expected file built from the head text in the user's org-roam config, quoted read-only, with a comment saying so.
- [ ] **Step 2:** Run `cargo test -p org-core --test capture`. Expected: FAIL.
- [ ] **Step 3:** Implement. Where Emacs disagrees with a rule in "Builder's calls", Emacs wins and the report says so. The one exception is the pure-insert rule, which wins over Emacs, as `KNOWN_DIFFS` records.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): capture placement, checked against Emacs`.

---

## Part B — keys, the capture panel and the filing engine

### Task 8: en-ext — agenda and capture commands, keys and menus

**Files:**
- Modify: `crates/en-ext/src/lib.rs`, `crates/en-ext/tests/keys.rs`, `crates/en-editor/src/actions.rs`, `crates/en-app/src/commands.rs`, `crates/en-app/src/menu_bar.rs`

**Interfaces:**
- Consumes: the key tables above; plan 5's `which_key` (the hints for `C-c a` and `C-c c` come from the same tables).
- Produces:
  - the Workspace commands, the capture commands and the Agenda-tab commands;
  - contexts `Agenda` and `CapturePanel` (constants in `en-ext` like `FIND` and `TODO_SELECT`);
  - the `capture::abort` rows in `CapturePanel`.

  If `C-c C-c` has no owner on main (plan 6 not landed), this task adds `editor::ctrl_c_ctrl_c` with only the capture arm, its row copied exactly from plan 6's table, and says so in the report.

- [ ] **Step 1: Write the failing tests.**
  - `capture_keys_per_preset`: the tables above, for all three presets.
  - `abort_rows_in_capture_panel_only`: `capture::abort` has rows only in `CapturePanel`, and no plan-7 row is in `OrgEditor`.
  - `agenda_keys_in_context`: the `Agenda` context rows. None duplicates a `Workspace` row, and there is no `escape` row.
  - `no_new_shadowing`, `no_prefix_clash`, `no_conflicts` pass in every preset. `C-c a` and `C-c c` are leaf keys, and the `C-c` prefix is otherwise unchanged. If plan 6 has landed, its rows are in the table, and `ctrl-alt-c` has no plan-7 row.
  - `windows_has_no_ctrl_x_or_ctrl_c_prefix`.
  - `menus_show_keys`: `Capture…`, `Agenda` and `All TODOs` show their labels.
  - `mx_names`: each M-x name resolves.
- [ ] **Step 2:** Run `cargo test -p en-ext` and `cargo test -p en-app --test menu_bar`. Expected: FAIL.
- [ ] **Step 3:** Implement. Every key string is only in `en-ext`.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(ext): agenda and capture commands, keys and menus`.

### Task 9a: en-app — capture state: role, templates, phases and events

**Files:**
- Create: `crates/en-editor/src/role.rs`, `crates/en-app/src/capture.rs`, `crates/en-app/tests/capture.rs`. Also `crates/en-app/src/motion/{mod.rs, events.rs}` only if plan 8's Task 2 has not landed: `events.rs` holds plan 8's `MotionEvent` verbatim, and `mod.rs` holds only `pub mod events;`.
- Modify: `crates/en-editor/src/editor.rs`, `crates/en-app/src/{settings.rs, workspace.rs, lib.rs}`

**Interfaces:**
- Consumes: Task 7a's `prompts_of` and `expand`, Task 8's commands, plan 5's `link_home`, plan 8's `MotionEvent` contract.
- Produces:
  - `Role`, `OrgEditor::new_scratch`;
  - `CaptureTemplate`, `TargetSpec`, `default_templates`;
  - settings `capture_templates`, `capture_default`, `agenda_default`, `agenda_files`, `agenda_exclude`, `agenda_plain_timestamps`;
  - `Workspace::{capture_start, capture_phase, capture_filed_count}`;
  - `CapturePhase`, `FilingTarget`, `impl EventEmitter<MotionEvent> for Workspace`.

  This task holds the panel's state and a minimal view. It does not file (Task 10a) and has no picker or prompts (Task 9b).

- [ ] **Step 1: Write the failing tests** (`tests/capture.rs`; the clock is fixed):
  - `default_templates_are_the_users`: `t` is an entry `* %?%i\n` with target `Headline { file: "tasks.org", headline: "INBOX" }`, `empty_lines_before 1` and `after 1` (open question 3's default). `d` is the dailies one.
  - `capture_default_opens_t`: `C-c c` opens the panel with template `t`, editor text `* ` and the caret after it. The tab underneath keeps its caret and fold state.
  - `placeholders_filled`:
    - `%U` and `%<%H:%M>` use the clock;
    - `%a` is `[[file:~/org/x.org::*Heading]]` for a caret in a heading of the active tab, and `[[file:~/org/x.org]]` outside any heading (with `link_home` giving `~/`);
    - `%i` is the active selection, LF-normalised.
  - `second_capture_focuses_first`: echo `A capture is already open`.
  - `cancel_clears_panel`: `capture::abort` through `run_command` closes it (the keys are tested in Task 9b), the echo is `Capture cancelled`, and no file is written (`file_writes()` is 0; plan 4's counter).
  - `phase_events_after_state`:
    - opening emits `MotionEvent::CaptureOpened`, and `capture_phase()` is already `Open` when it fires;
    - cancelling emits `CaptureAborted`, and `capture_phase()` is already `Cancelled` or `Closed` when it fires;
    - plan 7 emits no other event type.
  - `panel_ids_are_stable`: the element ids `capture-panel`, `capture-header`, `capture-target` and `capture-editor` exist while the panel is open.
  - `typing_in_panel_keeps_tab_unchanged`: edits in the panel never touch the tab's document or dirty state.
  - `scratch_editor_never_saved`: the capture editor has `path() == None`, and autosave, blur and quit never reach it.
- [ ] **Step 2:** Run `cargo test -p en-app --test capture`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): capture state, templates, role and motion events`.

### Task 9b: en-app — the capture panel view, the picker, prompts and key dispatch

**Files:**
- Create: `crates/en-app/src/capture_panel.rs`, `crates/en-app/tests/capture_panel.rs`
- Modify: `crates/en-app/src/{capture.rs, minibuffer.rs, workspace.rs, commands.rs, settings_page.rs}`, `crates/en-editor/src/editor.rs` (the role arms)

**Interfaces:**
- Consumes: Task 9a; plan 3's minibuffer and completing-read; Task 8's rows.
- Produces:
  - the panel view: the `CapturePanel` key context around the header and the editor (Shine/reading look, buttons), rendered inside the `Workspace` key context (`Workspace > CapturePanel > OrgEditor`), so that `app::save` and the Workspace rows still reach it;
  - the template picker, and the prompt sequence in the minibuffer;
  - the role arms in `editor::ctrl_c_ctrl_c` and `editor::refile`, and the panel check in `app::save`'s handler;
  - a read-only settings-page row listing the templates.

- [ ] **Step 1: Write the failing tests** (`tests/capture_panel.rs`):
  - `picker_when_default_empty`: with `capture_default` empty, `C-c c` opens a minibuffer picker listing `t Todo` and `d Daily`, and choosing `d` opens the panel. `M-x org-capture-select` does the same with the default set.
  - `prompts_in_minibuffer_first`: a template with `%^{Who|me|you}` first asks a completing-read in the minibuffer, and the panel does not exist yet. The answer `you` lands in the text, and the header shows it read-only. `mb::quit` there gives `Capture cancelled`, no panel, nothing written and `CaptureAborted`.
  - `save_in_panel_files_capture_not_tab`: in each preset, the save key (`alt-s`, `ctrl-s`, `cmd-s`) with focus in the panel runs `capture::finalize` (a stub that records the call). It never calls `save_file` for the tab underneath, even when that tab is dirty. With focus in a tab, the same key saves the tab as before.
  - `role_arms_dispatch`: `C-c C-c` and `C-c C-w` in the capture editor run `capture::finalize` and `capture::refile`, and in a normal editor run plan 6's (or the stub's) and plan 5's handlers.
  - `abort_keys`: `C-c C-k` (Emacs) and `escape` (Windows, macOS) in the panel run `capture::abort`. Outside the panel, `escape` still runs `app::leave_zen`.
  - `template_text_never_evaluated`: a `%(…)` template shows `Not supported in plan 7: …` in the header, and nothing runs.
- [ ] **Step 2:** Run `cargo test -p en-app --test capture_panel`. Expected: FAIL.
- [ ] **Step 3:** Implement. The panel sits above the workspace. Its look follows the Shine/reading design language, and plan 8 may restyle and animate it.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): the capture panel, template picker, prompts and keys`.

### Task 10a: en-app — the filing engine: closed and new files (HIGH-RISK)

**Files:**
- Create: `crates/en-app/src/capture_file.rs`, `crates/en-app/tests/capture_file.rs`
- Modify: `crates/en-app/src/{capture.rs, saving.rs, outline_move.rs, workspace.rs}`
  - `Why::Capture`: like `Command` but silent.
  - `outline_move`'s preflight is made `pub(crate)` if it is private.
  - A no-op `draft_filed()` / `draft_filing(rel)` hook pair that Task 11a fills.

**Interfaces:**
- Consumes: Task 7b's `capture_place`; plan 4's `load`, `save`, `FileState`, `emacs_lock`; plan 5's `Basis`, its preflight and `find_tab`.
- Produces: `FileOutcome`, `FileTarget`, `Workspace::capture_file`, with the two *disk* rows of the table below. `capture::finalize` calls it. It sets `CapturePhase::Filing` before the write, then `Filed` or `Refused` after, and emits `MotionEvent::CaptureFiled` once `Filed` is set.

The cases (target `T`; *buffer* = open in a tab, *disk* = not open). Every case runs the preflight first, with disk reads off the UI thread:

| T | steps after the preflight | task |
|---|---|---|
| disk, exists | `load` once, `capture_place` on that text, `save` through the door with `Expect::File(that load's disk)` on the background executor. `Filed { saved: true }` on `Ok`. | 10a |
| disk, missing (`Head` only) | The name passes the `Head` path rules (Builder's calls) and its folder exists inside the root. `capture_place` runs on an empty doc plus `new_file_text`, and `save` uses `Expect::Absent`. A missing file for any other target is `Refused` (`<name> does not exist; nothing was captured`). | 10a |
| buffer, clean | Recompute `capture_place` from the live document in the same main-thread turn, after re-checking that `version()` equals the preflight's, that it is not `saving`, and that there is no pause. Apply as one undo step (the entry arrives folded), then `save_file(T, Why::Capture)`. `Filed { saved: true }` only on `Saved`; otherwise `Filed { saved: false }`, and the echo says the file is unsaved. | 10b |
| buffer, dirty | The same apply, as one undo step, with **no save**. `Filed { saved: false }`, and the echo is `Captured to <name> (unsaved: the file has other changes)`. | 10b |

**A file opened during filing.**
- **Between the preflight and the door write:** the closed-case write is `Refused`. The engine re-checks `find_tab` on the main thread just before dispatching the write.
- **While a door write is already running:** plan 5's rule applies. The tab read the disk either before or after the write, and its `FileState.expect` comes from *its own load*, never from the door's returned `Disk`. If the tab read the old bytes, its next save therefore conflicts, and the captured entry is never overwritten.

**After a closed-file write,** the index entry is refreshed with `set_entry` and the `AgendaSource` follows. A new file is added the same way.

- [ ] **Step 1: Write the failing tests** (`tests/capture_file.rs`). Everything runs in a `TempDir`, and every writing line ends `// gate: allowed`.
  - `closed_target_inserts`: a closed `tasks.org` without `INBOX` gets `* INBOX` and the entry in one write. The file's other bytes are identical.
  - `capture_is_pure_insert`: for each template/target pairing and for every file kind (LF, CRLF, BOM, no final newline, empty), removing the inserted text from the written file gives the original.
  - `closed_target_checks_hash`: the file changes on disk between preflight and write (a hook in the test seam). The result is `Refused` or `Failed` with `changed on disk`, nothing is written, and the panel stays open.
  - `locked_target_refused`: with a dangling `.#tasks.org` symlink, the capture is refused before any write and the text is kept.
  - `refused_keeps_panel_and_text`: every refusal above leaves `capture_phase()` at `Refused(..)`, the panel open and the text unchanged. Draft presence is Task 11a's test.
  - `closed_write_fails_panel_stays`: the folder is 0555 (`set_permissions … // gate: allowed`, restored at the end). The result is `Failed`, nothing is written, and the panel is open with the text.
  - `file_opened_during_filing`: a tab opens the target after the preflight. The closed path refuses, and nothing is written.
  - `tab_loaded_old_bytes_conflicts_on_save`: a tab opens the target while the door write runs, and the test seam makes it read the old bytes. Its next save is a conflict, and the file still holds the captured entry.
  - `head_new_file`: the `d` template with no daily file creates `dailies/2026-11-21.org` with `Expect::Absent`.
    - A missing `dailies/` folder gives `dailies/ does not exist; nothing was captured`.
    - A pattern giving `../x.org`, an absolute path, `.hidden.org` or `x.txt` gives the `not a file in the org folder` refusal.
    - No directory is ever created.
  - `missing_target_refused`: `tasks.org` absent with a `Headline` target gives `tasks.org does not exist; nothing was captured`.
  - `counts_per_target`: `capture_filed_count(rel)` rises by one per filed capture.
  - `phase_filing_then_filed`:
    - `Filing` is set after the panel text is read and before the write;
    - the file has already changed when `Filed` is set and `CaptureFiled { file, heading_offset }` is emitted;
    - `heading_offset` is the INBOX heading's offset in the new text;
    - `FilingTarget.sidebar_key` is the file's sidebar row, or the heading's row when that heading has one.
  - `no_door_write_for_index_cache_only`: capture writes only the target file, and the gate's grep is unchanged.
- [ ] **Step 2:** Run `cargo test -p en-app --test capture_file`. Expected: FAIL.
- [ ] **Step 3:** Implement. The order inside the engine is: read the panel text; set `Filing` (and call `draft_filing(rel)`); run the preflight; compute from the loaded text; write; and only then call `draft_filed()` and close the panel.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): file a capture into a closed or new file through the one door`.

### Task 10b: en-app — the filing engine: open buffers (HIGH-RISK)

**Files:**
- Create: `crates/en-app/tests/capture_dirty.rs`
- Modify: `crates/en-app/src/{capture_file.rs, workspace.rs}`

**Interfaces:**
- Consumes: Task 10a; plan 4's `save_file`, `EditKind::Op` and `FileState`; plan 5's buffer preflight.
- Produces: the two *buffer* rows of Task 10a's table, `immediate_finish` and `jump_to_captured`.

- [ ] **Step 1: Write the failing tests** (`tests/capture_dirty.rs`).
  - `paused_or_saving_or_lossy_refused`: each of those states on an open target is refused with the exact message. Nothing changes in the buffer.
  - `stale_version_refused`: the buffer changes between the preflight and the apply. The capture is refused, and the text stays in the panel.
  - `open_file_never_door_written`: a capture into an open tab changes the buffer and writes only through `save_file`. A test hook counts door writes, and the count is zero for this case.
  - `clean_open_target_saved`: a clean open buffer gets the entry as one undo step and is saved. The disk equals the buffer.
  - `dirty_target_not_saved`: an open buffer with unrelated unsaved edits gets the entry. The disk is unchanged, `FileState` shows dirty, and the echo is the unsaved text.
  - `dirty_target_one_undo_step`: `C-/` removes only the entry and leaves the user's own edits.
  - `crlf_buffer_takes_crlf`: a CRLF open buffer gets `\r\n` everywhere in the entry, even when `%i` came from an LF tab.
  - `datetree_and_olp_targets`: both resolve on a live buffer, to a heading chosen by title in the live text, even when the index is stale.
  - `heading_target_by_title_not_by_offset`: the index is stale because a heading was inserted above in the open buffer. The entry still lands under the right heading.
  - `immediate_finish_and_jump`: `immediate_finish` files at once. `jump_to_captured` opens the target on the new entry, which is a heading navigation and no write.
- [ ] **Step 2:** Run `cargo test -p en-app --test capture_dirty`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): file a capture into an open buffer; never save a dirty one`.

### Task 11a: en-app — capture drafts

**Files:**
- Create: `crates/en-app/src/capture_draft.rs`, `crates/en-app/tests/capture_draft.rs`
- Modify:
  - `crates/en-app/src/{capture.rs, capture_file.rs (the draft hooks), workspace.rs}`;
  - `crates/en-app/src/app_data.rs`: `AppData::remove(name)` only. It follows `write`'s name rule, a missing file is `Ok`, and the gate's grep already allows this file.

**Interfaces:**
- Consumes: Tasks 9a, 9b, 10a and 10b.
- Produces: `capture-draft.json` through `AppData::write`/`remove`, holding the template id, the answers, the text, the origin, the caret and `filing`; and the startup offer.

- [ ] **Step 1: Write the failing tests.**
  - `draft_written_while_editing`: after an edit and 500 ms of clock, the draft exists in the app data folder (a tempdir) with the template id, answers, text, origin file, caret and `filing: None`. The user's files are untouched.
  - `draft_flushed_at_filing`: an edit followed at once by `C-c C-c` (no 500 ms wait) writes the draft synchronously, with the latest text and `filing: Some("tasks.org")`, before the preflight starts.
  - `draft_survives_crash`: drop the workspace without closing the panel. A new workspace offers `Resume the unfinished capture?`. Accepting restores the panel with the same text and caret; declining deletes the draft.
  - `crash_after_write_offers_with_warning`: the test seam stops after the door write and before `draft_filed()`. The next start offers `Resume the unfinished capture? It may already be in tasks.org`.
  - `draft_deleted_only_after_filing`:
    - while a filing is `Refused` or `Failed`, the draft stays and is written back with `filing: None`;
    - after `Filed`, it is gone;
    - after `C-c C-k`, it is gone.
  - `draft_never_contains_other_files`: the draft holds only the capture's own text and the origin path.
  - `app_data_remove`: `remove` deletes only a plain name in the app data folder, refuses a path with a separator, and returns `Ok` for a missing file.
- [ ] **Step 2:** Run `cargo test -p en-app --test capture_draft`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): crash-safe capture drafts`.

### Task 11b: en-app — `C-c C-w` refile from capture, and asking before cancel

**Files:**
- Create: `crates/en-app/tests/capture_refile.rs`
- Modify: `crates/en-app/src/{capture.rs, refile_ui.rs, workspace.rs}`

**Interfaces:**
- Consumes: Tasks 10a, 10b and 11a; plan 5's `refile_ui` and `DestRef`.
- Produces: `capture::refile` and the cancel confirmation.

- [ ] **Step 1: Write the failing tests.**
  - `cancel_asks_when_text_changed`: Escape in the Windows preset on edited text asks first. On untouched text it just closes.
  - `refile_from_capture`:
    - `C-c C-w` opens the refile picker (plan 5).
    - Choosing `<file>/<path>` files the text as a child of that heading through `capture_file` (`FileTarget::Refile`), with the same preflight and outcomes.
    - The heading is decided by the `DestRef`'s basis and `heading_matching`. A stale basis is refused, and the text is kept.
    - The panel closes only on `Filed`.
    - A non-`entry` template echoes Org's message and files nothing.
  - `refile_into_open_dirty_file_not_saved`: the same rule as Task 10b.
  - `refile_cancel_keeps_panel`: Escape in the picker returns to the panel.
  - `refile_draft_flushed`: the draft is written with `filing: Some(<destination rel>)` before the refile's preflight.
- [ ] **Step 2:** Run `cargo test -p en-app --test capture_refile`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): refile from capture, confirm before cancel`.

---

## Part C — the agenda

### Task 12: en-app — the Agenda tab

**Files:**
- Create: `crates/en-app/src/agenda_view.rs`, `crates/en-app/tests/agenda_view.rs`
- Modify: `crates/en-app/src/{workspace.rs, tab_strip.rs, lib.rs}`

**Interfaces:**
- Consumes: Tasks 2 (`AgendaSource`), 3, 5 and 8; plan 3's `TabContent::Collect` pattern; plan 8's `MotionEvent::AgendaViewChanged`.
- Produces: `TabContent::Agenda`, `Workspace::{open_agenda, agenda_state}`, `ViewId` and `ViewId::as_string`, `AgendaState`, the view keys of the `Agenda` context, and the stable ids.

- [ ] **Step 1: Write the failing tests** (the clock is fixed, and the index is built from tempdir files):
  - `c_c_a_opens_week_agenda`: `C-c a` opens one tab titled `*Agenda*`, with 7 days from the Monday before today. Its `active_path` is `None`, and history skips it. A second `C-c a` focuses it.
  - `rows_come_from_the_index`: the rows equal `build_agenda` on the workspace's `AgendaSource`. No file is read: a test seam counts `org_store::load` calls, and the count is 0.
  - `span_and_navigation`: `d`/`w`/`m` change the span, `f`/`b` move by the span, and `.` returns to today. Each emits `AgendaViewChanged { from, to }`, and the state has changed first.
  - `view_change_event`: `from` and `to` are the old and new `ViewId::as_string()`, and the event fires after `agenda_state()` already shows `to`.
  - `empty_week_message`: `Nothing scheduled`.
  - `agenda_files_setting`: `agenda_files` and `agenda_exclude` narrow the files (`FileSet`), and an unlisted file's rows are absent.
  - `refresh_follows_index`: after an index refresh (a file edited and saved), the agenda rebuilds. The keys of unchanged rows stay the same, and the changed row shows its new state. Plan 7 emits no row event.
  - `large_index_off_thread`: with more than `SYNC_MAX` planning headings, the build runs on `background_spawn` over a clone of the `AgendaSource`. A newer request wins over an older one that finishes later (generation counter).
  - `rebuild_only_with_tab`: with no agenda tab open, an index refresh starts no agenda build.
  - `row_ids_stable`: `agenda-day:2026-11-21` and `agenda-row:<key>` ids exist for drawn rows. Rows are virtualised: only visible ones are built.
  - `time_grid_rows`: today shows hour lines and the `now` line only when it has a timed row.
  - `selection_keys`: `n`/`p`/arrows move the selected row, and `q` closes the tab.
- [ ] **Step 2:** Run `cargo test -p en-app --test agenda_view`. Expected: FAIL.
- [ ] **Step 3:** Implement.
  - **Row contents:** category, time, keyword (TODO face from the settings), priority, title, then tags right after the title (`org-agenda-tags-column 0`), plus the `lead` text on warning and overdue rows.
  - **Day headers** use the Shine design language.
  - No animation code.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): the Agenda tab — day and week views from the index`.

### Task 13a: en-app — jump, and change state in a closed file, from the agenda (HIGH-RISK)

**Files:**
- Create: `crates/en-app/src/agenda_actions.rs`, `crates/en-app/tests/agenda_actions.rs`
- Modify: `crates/en-app/src/{agenda_view.rs, todo_ui.rs, workspace.rs, saving.rs}`

**Interfaces:**
- Consumes: Tasks 6 and 12; plan 4's `set_todo`, `todo_select`, `load`, `save`; plan 5's `HeadingRef`, `Basis`, preflight, `indexed_heading_ref` and `heading_matching`.
- Produces: `agenda_jump`, `agenda_todo` (with the closed-file path, and every refusal for both paths), `AgendaOutcome`, and the `t` and Enter/Tab handlers.
  - `agenda_todo` runs the same `set_todo` as `C-c C-t` (same `TodoHow`, same logging settings, same clock, same repeater op) on the heading the row's `HeadingRef` names.
  - A closed file is loaded only after every prompt is answered.

- [ ] **Step 1: Write the failing tests.**
  - `jump_opens_and_shows_heading`: Enter on a row opens its file in a tab (or focuses it), unfolds to the heading and puts the caret on it. A closed file's index offset is checked with `heading_matching` before landing. On a mismatch the jump lands on the nearest equal olpath and echoes nothing, because a jump is read-only.
  - `jump_other_keeps_agenda`: Tab opens the heading in a split and leaves the agenda.
  - `state_change_closed_file`:
    - `t` on a row of a closed file prompts (plan 4's fast selection or cycle);
    - after the answer, it loads the file once, checks the basis and `heading_matching` against that load, applies `set_todo`, and writes with `Expect::File(that load's disk)`;
    - the file's bytes equal what `C-c C-t` in a tab produces (compared against the same op in an editor);
    - the index entry and the agenda row update.
  - `note_prompt_then_load`: a `DONE(@)` change asks for the note first. The file changes on disk while the note prompt is open, so the load after the prompt does not match the basis, the change is refused, and nothing is written.
  - `stale_basis_refused`: the buffer changed after the agenda was built. The echo is `The outline changed; nothing was changed`, nothing is written, and the agenda refreshes.
  - `repeated_titles_right_heading`: two headings in one file have the same title, and the second one's row changes only the second.
  - `disk_changed_since_index_refused`: a closed file changed on disk after indexing gives `<name> changed on disk; nothing was changed`.
  - `locked_paused_lossy_refused`: each is refused with plan 5's wording, and nothing is written.
  - `no_other_bytes_changed`: only the keyword line, CLOSED/planning, the log item and the properties drawer change, per `set_todo`'s own contract.
- [ ] **Step 2:** Run `cargo test -p en-app --test agenda_actions`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): jump to a heading and change a closed file's TODO state from the agenda`.

### Task 13b: en-app — change state in an open file from the agenda (HIGH-RISK)

**Files:**
- Create: `crates/en-app/tests/agenda_actions_open.rs`
- Modify: `crates/en-app/src/{agenda_actions.rs, workspace.rs}`

**Interfaces:**
- Consumes: Task 13a; plan 4's `save_file`, `EditKind::Op` and autosave; plan 5's buffer preflight.
- Produces: the open-file path of `agenda_todo`. The op applies to the buffer as one undo step, after re-checking `version()` against the row's `Basis::Buffer` and `heading_matching` on the live text in the same turn. It emits whatever `C-c C-t` emits in that buffer.

- [ ] **Step 1: Write the failing tests.**
  - `state_change_open_file`: the op applies to the buffer as one undo step, nothing is door-written, and saving follows autosave.
  - `logging_matches_c_c_c_t`: with the `LOGDONE`/`logdrawer` settings, `DONE(d!)` and a `- State` log line give the same bytes as in-buffer `C-c C-t`, for both an open and a closed file.
  - `repeating_task_done_from_agenda`: a `+1w` item marked done is shifted, reset and logged, and gets `:LAST_REPEAT:`. The row's date moves in the agenda.
  - `dirty_open_file_not_saved_by_agenda`: with autosave off, a state change in a dirty buffer leaves it dirty and the disk unchanged.
  - `state_first`: when the agenda refreshes after the change, the buffer and the index entry have already changed, and a done row has left the open list.
- [ ] **Step 2:** Run `cargo test -p en-app --test agenda_actions_open`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): change an open file's TODO state from the agenda`.

### Task 14: en-app — filters, the global TODO list and the dispatcher

**Files:**
- Create: `crates/en-app/tests/agenda_filter.rs`
- Modify: `crates/en-app/src/{agenda_view.rs, minibuffer.rs, workspace.rs}`

**Interfaces:**
- Consumes: Tasks 5, 8, 12 and 13a.
- Produces: the `todo` and `match` views (`todo_list`, `match_list` over `AgendaSource`, off the UI thread past `SYNC_MAX`), the `/` filter prompt, the `C-c a` dispatcher when `agenda_default` is empty, and `\` to clear.

- [ ] **Step 1: Write the failing tests.**
  - `todo_list_view`: `M-x org-todo-list` opens the list view with every active TODO across the folder. The rows come from the index, and a count shows in the tab title.
  - `filter_prompt`: `/` opens the minibuffer and `+work-home` filters the current view. An invalid match echoes Org's wording. `\` clears the filter, and the filter survives `f`/`b`.
  - `keyword_and_priority_filters`: `TODO="NEXT"` and `PRIORITY="A"`.
  - `tags_view`: `M-x org-tags-view` prompts for a match and shows every matching heading, done ones included.
  - `dispatcher_when_default_empty`: with `agenda_default` empty, `C-c a` shows `a`, `t` and `m`, and `t` opens the list.
  - `change_state_in_list`: `t` on a list row uses Task 13a's path.
  - `view_switch_events`: switching between the agenda, todo and match views emits `AgendaViewChanged` with the two views' strings.
  - `filter_changes_rows_state_first`: once a filter is applied, `agenda_state()` already holds only the matching rows, with their keys unchanged.
- [ ] **Step 2:** Run `cargo test -p en-app --test agenda_filter`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): agenda filters, the global TODO list and the dispatcher`.

### Task 15: full gate, Windows build, the user's check and the branch review

**Files:**
- Modify:
  - `docs/perf.md`: an "Agenda and capture" line with the week agenda build time on the corpus-sized index, the time from `C-c C-c` to `Filed` for a closed target, and the index scan with and without `plain_stamps` (Task 2's number);
  - `CLAUDE.md`: a "Plan 7 (agenda and capture) rules" section with:
    - no new writer; `AppData::remove` is the only new delete;
    - capture is a pure insert (`:empty-lines` pads and never deletes) and never saves a dirty buffer;
    - the keys `C-c a`, `C-c c` (Windows `Ctrl+Shift+A`/`C`), and `C-c C-c`/`C-c C-k`/`C-c C-w` in the capture panel (abort rows in `CapturePanel`, the rest through role arms and `app::save`);
    - the exact context list brought up to date: plan 3's five, plan 4's `FindBar > Input`, `TodoSelect` and `SettingsPage`, and plan 7's `Agenda` and `CapturePanel`;
    - plan 7 emits plan 8's `MotionEvent` and defines no event type, and the stable ids;
    - `capture-draft.json` in app data, flushed at `Filing`;
    - the golden drivers' clock pin (`tools/org-golden-clock.el`);
  - `docs/superpowers/plans/2026-11-17-emacsnext-roadmap.md`: a row for plan 7 and the renumbering the requests file proposes.

- [ ] **Step 1:** Run `tools/gate.sh --full`. Expected: `gate: passed`. The fs-write grep must pass without any change.
- [ ] **Step 2:** Make the scratch root outside `~/org` and the Windows org folder. Reading those folders is fine; their content is never committed. Both `~/emacsnext-scratch/check/` and `C:\Users\<user>\emacsnext-scratch\check\` hold:
  - a copy of `~/org/tasks.org` (with no `INBOX` heading) and one copy with an `INBOX`;
  - a `dailies/` folder with two daily files;
  - an `agenda.org` made by hand with: SCHEDULED today, tomorrow and 3 days ago; a DEADLINE in 3 and in 20 days; a DEADLINE 2 days ago; a `+1w` repeater and a `++1w` and `.+1w`; a timed item with a range; a `[#A]` item; a DONE item with a date; two headings with the same title; a bare active timestamp in a body; an inherited tag from `#+FILETAGS`;
  - one CRLF file and one BOM file with a TODO;
  - a read-only file;
  - `en-cli gen-fixtures`'s `journal.org`.
- [ ] **Step 3:** Run `tools/run-windows.sh --build`, then take the timings named under Files on both roots and record them in `docs/perf.md`. Commit `docs: agenda and capture timings on Windows`.
- [ ] **Step 4:** Ask for the Opus branch review (Review Focus above). It gets one fix round, then the same reviewer checks the fix. Brief states the bar: blocking = breaks behaviour, tests, or the safety boundary below; everything else is a ledgered minor.
- [ ] **Step 5:** Ask for the visual check with `tools/board.sh wait <#this issue> "Visual check on Windows: run tools/run-windows.sh app --root '\\wsl.localhost\<distro>\home\<user>\emacsnext-scratch\check' (and again with --root 'C:\Users\<user>\emacsnext-scratch\check') and try …"`, with this checklist:
  - **Agenda (Emacs preset):**
    - `C-c a` opens the week agenda; compare it with the same folder in your Emacs (`C-c a` there needs `org-agenda-files` set to the scratch `agenda.org`; for the check, `(setq org-agenda-files '("~/emacsnext-scratch/check/agenda.org"))`);
    - the warning, overdue and `Sched. nx` leads match;
    - `d` `w` `m` `f` `b` `.`;
    - `Enter` jumps, `Tab` splits, `n`/`p` move;
    - the time grid and now line;
    - `/` with `+work-home` and `TODO="NEXT"`, `\` clears; `M-x org-todo-list`.
  - **State change:** `t` on a closed file's row and on one open in a tab (with and without unsaved edits); a repeating task: the stamp moves, the log line and `:LAST_REPEAT:` appear (compare with Emacs on a copy); `C-/` undoes it in the open tab.
  - **Capture:**
    - `C-c c` opens the panel at once with `* ` and the caret after it, without moving the tab underneath;
    - `C-c C-c` files it under `INBOX` (created when missing) with one blank line each side. Check that only the entry is added (`git diff --no-index` against the copy from before). To compare with Emacs on another copy, first evaluate `(setq org-capture-templates '(("t" "Todo" entry (file+headline "~/emacsnext-scratch/check/tasks.org" "INBOX") "* %?%i\n" :empty-lines 1)))`: your `init.el` never sets this variable (open question 3). Emacs may also remove extra blank lines where this app keeps them (open question 7);
    - `C-c C-k` cancels with nothing written;
    - `C-c C-w` refiles to another file and heading;
    - `%a` and `%i` from a selection; the `d` Daily template makes a new `dailies/<date>.org` with an `:ID:`.
  - **Safety:**
    - capture into a file open in a tab with unsaved edits: the entry appears, the file stays unsaved, the echo says so, `C-/` removes only the entry;
    - capture into a file with an Emacs lock (start `emacs -Q` on it without saving): refused, the panel keeps the text;
    - capture into the read-only file: refused, the text is kept;
    - kill the app with a panel open and restart: the draft is offered;
    - with a tab open with unsaved edits, `M-s` (Emacs) or `Ctrl+S` (Windows) inside the panel files the capture and does not save that tab;
    - Windows preset: `Ctrl+S` files, Escape cancels, and `Ctrl+Shift+A`/`Ctrl+Shift+C` open the agenda and the panel. If you type accents with AltGr, check that `á` and `©` still type in a tab;
    - a template with `%^{Who|me|you}` (add one to `settings.json`) asks in the minibuffer before the panel opens.
  - **Hooks (for plan 8, no animation yet):** nothing to see; the panel opens and files at once.

  The user's notes become follow-up issues. The plan is done when the user resumes the issue.

## The safety boundary (one line, for the review and for later plans)

**Plan 7 changes a user file only by inserting the one captured block, or by one TODO-state edit on the heading a row names, into a file that passed the preflight (no Emacs lock, no pause, not lossy, not saving, disk equal to what the write was computed from), through `org_store::save` for a closed file or an open tab's own buffer; the captured text leaves the panel and its draft only after it is in that buffer or on disk; a buffer with other unsaved edits is never saved by capture; inserting never deletes a byte (`:empty-lines` pads only), and the draft is flushed before the first write.**

## Notes for later plans

- **Plan 8 (motion layer)** animates what this plan names, using its own `MotionEvent`, which plan 7 emits, and the stable ids:
  - the capture panel rises on `CaptureOpened`;
  - on `CaptureFiled { file, heading_offset }` it flies to the sidebar row and pulses the target with the `capture_filed_count` badge;
  - it fades on `CaptureAborted`;
  - agenda views change on `AgendaViewChanged`.

  Plan 8 may only decorate: the state has already changed when each event fires.
  - **`CaptureFiled` means "filing confirmed".** For a dirty target, that is the buffer insert, not a save, so plan 8's Task 7 comment ("after the save succeeded") should say "after the filing is confirmed".
  - **Variants plan 7 does not emit.** Row enter/leave in the agenda, a refused-capture shake and a filing-start effect have none. If plan 8 wants them, it adds the variants to its own contract (`AgendaRowsChanged`, `CaptureRefused`, `CaptureFiling`), and the emit is then one line in `agenda_view.rs` / `capture_file.rs`.
- **Plan 9 (rich views)** can reuse `build_agenda` rows and `RowKey` for kanban cards, and `Filter`/`parse_match` for saved query views.
- Agenda follow-mode, clock tables, habits, bulk actions, custom agenda commands, `S`/`D` (schedule and set deadline from the agenda, after plan 6), diary and sexp entries, `file+regexp` and `function` targets, `%^t` date prompts, a template editor in the settings page, org-roam dailies as a plugin (the `d` template moves there), and rewriting links in a capture.
