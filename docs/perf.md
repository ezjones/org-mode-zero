# Plan 1 performance: Windows build and index timing

Date: 2026-11-17
Machine: AMD Ryzen AI MAX+ 395 (32 logical CPUs), 127 GB RAM visible to Windows 11 Pro, WSL2 (Fedora 43)
sharing 98 GB. Release builds (`opt + debuginfo`) of `en-cli`: Windows `x86_64-pc-windows-msvc` via
`tools/run-windows.sh`, Linux via `cargo build --release -p en-cli`.

Corpora (read only): WSL org folder `\\wsl.localhost\<distro>\home\<user>\org` (540 `.org` files, 64 MB on
disk); Windows org folder `C:\Users\<user>\Documents\org` (537 files, 20 MB). Largest file in both:
the largest corpus file (1,870,261 bytes). Generated journal: `en-cli
gen-fixtures` `journal.org` (3,501,022 bytes). Cache dir for Windows runs: `C:\Users\<user>\emacsnext-cache\...`.
Raw outputs: `.superpowers/loop/20261117-195404/step-13/` (untracked). "in N ms" is the index's own
timer; wall is the whole process including start-up (Windows runs go through `tools/run-windows.sh`).

## `index`

| Exe | Corpus path | Mode | parsed / cached | index ms | wall s |
|---|---|---|---|---|---|
| Windows | `\\wsl.localhost\...\org` | `--no-cache` | 540 / 0 | 2665 | 3.56 |
| Windows | `\\wsl.localhost\...\org` | cached, cold (builds cache) | 540 / 0 | 1987 | 2.82 |
| Windows | `\\wsl.localhost\...\org` | cached, warm (run 1 / run 2) | 0 / 540 | 445 / 485 | 1.42 / 1.56 |
| Windows | `C:\Users\<user>\Documents\org` | `--no-cache` | 537 / 0 | 34 | 0.73 |
| Windows | `C:\Users\<user>\Documents\org` | cached, cold | 537 / 0 | 34 | 0.88 |
| Windows | `C:\Users\<user>\Documents\org` | cached, warm (run 1 / run 2) | 0 / 537 | 16 / 20 | 0.96 / 1.06 |
| Linux | `~/org` | `--no-cache` | 540 / 0 | 62 | 0.08 |
| Linux | `~/org` | cached, cold | 540 / 0 | 75 | 0.19 |
| Linux | `~/org` | cached, warm | 0 / 540 | 31 | 0.29 |
| Linux | `/mnt/c/Users/<user>/Documents/org` | `--no-cache` | 537 / 0 | 877 | 0.91 |

Wall time on Windows has about 0.5 to 0.9 s of fixed overhead (WSL interop launch of the exe), which
the in-process timer does not include.

## `bench` (parse median over 20 runs, file already read)

| Exe | File | Parse median |
|---|---|---|
| Windows | largest file of the WSL corpus (1.87 MB) | 3.68 ms |
| Windows | largest file of the Windows corpus (same name and size) | 3.51 ms |
| Windows | generated `journal.org` (3.5 MB) | 12.97 ms |
| Linux | largest file (1.87 MB) | 3.82 ms |
| Linux | generated `journal.org` (3.5 MB) | 20.13 ms |

## Step 3 check: "index ready under 2 s after start"

The cached run on the WSL path (Windows exe over `\\wsl.localhost`, the slowest realistic case) took 445 to
485 ms in-process and 1.4 to 1.6 s wall including process start. Both are under 2 s: **target met**, with the
cold cache build (1987 ms in-process, 2.8 s wall) being the only case at or above it. No target was changed.

Phase split: with a warm cache nothing is parsed, so the 445 ms is the stat plus cache-load pass over 9P
(about 0.8 ms per file). The cold run, which also reads and parses every file, costs 1987 ms, so reading the
64 MB over the 9P share dominates, not parsing: parse of the largest file is 3.7 ms, so the whole corpus parses
in well under 100 ms on Linux (62 ms total including reading from ext4). Parsing is not the bottleneck on any
path; file access over `\\wsl.localhost` is. Reading the same tree from Linux via `/mnt/c` shows the same
cross-filesystem penalty (877 ms against 62 ms).

## View (plan 2, task 5)

Linux release build, `en-cli bench-view <file>`: each figure is the median of 20 runs, SHOW ALL.
`rows` is `View::new`; `global cycle` is `cycle_global`; `viewport` is a cold styling of 60 rows from the
middle of the row list.

| File | classify | rows | global cycle | viewport |
|---|---|---|---|---|
| generated `journal(3_500_000, 7)` (3.5 MB) | 5.59 ms | 2.25 ms | 2.51 ms | 0.06 ms |
| a 657 KB note with one 655 KB section (read only) | 0.41 ms | 0.13 ms | 0.14 ms | 0.03 ms |

Budgets (`cargo test --release -p org-view -- --ignored`), measured on the same machine:

| Test | Budget | Measured |
|---|---|---|
| `classify_budget` (journal 3.5 MB) | < 40 ms | 6.0 ms |
| `global_cycle_budget` | < 30 ms | 2.7 ms |
| `viewport_budget` (60 cold rows) | < 8 ms | 0.06 ms |
| `huge_section_viewport_budget` (`big_section(655_000, 1)`) | < 8 ms / caret move < 2 ms | 0.13 ms / 0.004 ms |
| `long_line_viewport_budget` (`long_line(80_000)`) | < 8 ms cold / caret move < 4 ms | 1.15 ms / 1.09 ms |

The long line first measured 9.04 ms cold: `B::objs` in `org-view/src/display.rs` compared every
break point with every inline object (quadratic in the 1,055 objects of one line). It now sweeps the windows
with the set of covering objects, which gave the 1.15 ms above. `corpus.rs::styles_every_corpus_line` styles every
row of all 1,077 `.org` files in both folders (696,637 rows) and checks the offset round trip on each (about 10 s).

## Viewer on Linux (Task 12)

Date: 2026-11-18. Same machine as above (WSL2, Fedora 43). All figures are `journal(3_500_000, 7)` unless noted.

Headless proxy, `cargo test --release -p en-editor -- --ignored` (`crates/en-editor/tests/perf.rs`; GPUI's test text
system, which shapes less than DirectWrite does). Each figure is the action plus the frame it causes (the
test platform draws on `run_until_parked`):

| Test | Budget | Measured |
|---|---|---|
| `open_budget` (text in memory, parse, classify, rows, first drawn frame) | < 300 ms | 26 to 38 ms |
| `global_cycle_frame_budget` (median of 9) | < 50 ms | 3.7 to 4.6 ms |
| `caret_move_frame_budget` (Down, median of 20) | < 16 ms | 0.2 to 0.3 ms |
| `scroll_page_frame_budget` (PageDown, median of 20) | < 16 ms | 0.4 ms |
| `huge_section_scroll_budget` (`big_section(655_000, 1)`, PageDown, median of 20) | < 16 ms | 0.4 to 0.5 ms |
| `long_line_caret_frame_budget` (`long_line(80_000)`, heading to the long row, median of 9) | < 16 ms | 1.0 to 1.1 ms |

Real window, `en-app --timing FILE` (`crates/en-app/src/timing.rs`) on `journal.org` from `en-cli gen-fixtures`,
release build, three runs:

    open 33.4 ms, first frame 2611.8 ms, global cycle 5.5 ms (median of 9), scroll page 0.9 ms (median of 20), caret move 0.8 ms (median of 20)
    open 33.7 ms, first frame 2813.7 ms, global cycle 5.4 ms (median of 9), scroll page 1.2 ms (median of 20), caret move 1.0 ms (median of 20)
    open 32.9 ms, first frame 3118.4 ms, global cycle 5.3 ms (median of 9), scroll page 1.1 ms (median of 20), caret move 0.9 ms (median of 20)

How to read it:

- The window is real, but this WSL2 has no GPU: GPUI renders through Mesa's `dzn` software Vulkan and
  WSLg's X11 (the run needs `DISPLAY=:0 WAYLAND_DISPLAY=`; with `DISPLAY` unset GPUI never gets a window).
  `first frame` (2.6 to 3.1 s) is mostly that GPU and swapchain setup, so it is not a figure for the Windows gate.
- `open` is read, parse, classify and build rows; the platform window is created in between and not counted.
  The spec's 300 ms gate is `open` plus `first frame` on Windows; Task 13 measures that.
- The window never gets a display tick here (the X11 refresh loop does not start, so GPUI draws only the
  first frame by itself). `--timing` therefore draws the frame on the spot after each action (`Window::draw`:
  layout, paint, scene build; not the GPU submit) and checks that exactly one frame was rendered. The action
  figures are the work done and exclude the wait for the display. Task 13 applies the same method on Windows.
- Actions are dispatched through the editor's focus handle (`CycleGlobal`, `PageDown`, `Down`); the file opens
  with every row shown (`Startup::ShowAll`), the heaviest start, and the global cycle goes through all three states.

## Viewer on Windows (Task 13)

Date: 2026-11-18. Release build, Windows, real window, `en-app.exe --timing FILE`. Same method as the Linux
section: the frame is drawn on the spot after each action; `open` here is open plus first frame as the spec
gates it. Spec gates: open 300 ms, global cycle 50 ms, frame 16 ms. All figures in ms; medians as on Linux
(cycle of 9, scroll and caret of 20).

| File | Run | open | first frame | global cycle | scroll page | caret move |
|---|---|---|---|---|---|---|
| `journal.org` (gen-fixtures, `C:\` scratch) | 1 | 25.9 | 24.5 | 11.3 | 1.2 | 1.1 |
| | 2 | 29.8 | 22.2 | 8.9 | 1.2 | 1.0 |
| | 3 | 31.9 | 20.2 | 10.4 | 1.5 | 1.3 |
| Largest corpus file (1,870,261 bytes) via `\\wsl.localhost\<distro>\home\<user>\org\...` | 1 | 75.1 | 19.5 | 4.4 | 0.9 | 0.8 |
| | 2 | 47.4 | 20.1 | 4.4 | 0.8 | 0.8 |
| | 3 | 57.3 | 18.2 | 5.1 | 1.0 | 0.9 |
| Same file via `C:\Users\<user>\Documents\org\...` | 1 | 12.5 | 19.3 | 4.9 | 1.0 | 0.9 |
| | 2 | 12.9 | 19.4 | 5.8 | 1.0 | 0.9 |
| | 3 | 13.0 | 17.0 | 5.1 | 1.0 | 0.9 |

All within the gates (open plus first frame is at most about 100 ms against 300 ms; cycle at most 11.3 ms against
50 ms; scroll and caret at most 1.5 ms against 16 ms). The visual check is the user's (issue #29).

## Navigation shell (Task 14)

2026-11-18, release build on Windows, `tools/run-windows.sh bench-search ROOT "roof" "meeting notes" "the a"`.
Query time is the median of 9 runs.

| Root | Corpus | Built in | Resident | "roof" | "meeting notes" | "the a" |
|---|---|---|---|---|---|---|
| `\\wsl.localhost\<distro>\home\<user>\org` | 540 files, 18.7 MB | 3998 ms | ~63 MB | 29 hits, 2.5 ms | 11 hits, 6.4 ms | 60 hits, 26.1 ms |
| `C:\Users\<user>\Documents\org` | 537 files, 18.7 MB | 866 ms | ~63 MB | 29 hits, 2.4 ms | 11 hits, 5.4 ms | 60 hits, 21.1 ms |

All medians are under the 50 ms budget. `tools/gate.sh --full` passed (130 s).

Viewer timing with the navigation shell, 2026-11-18, same release build, `tools/run-windows.sh app --timing FILE` on
the largest corpus file (1,870,261 bytes); method and
columns as in "Viewer on Windows" above. All figures in ms.

| Path | Run | open | first frame | global cycle | scroll page | caret move |
|---|---|---|---|---|---|---|
| `\\wsl.localhost\<distro>\home\<user>\org\...` | 1 | 26.6 | 16.3 | 3.9 | 1.0 | 0.5 |
| | 2 | 27.6 | 18.1 | 2.6 | 0.6 | 0.5 |
| | 3 | 27.3 | 17.0 | 2.9 | 0.5 | 0.5 |
| `C:\Users\<user>\Documents\org\...` | 1 | 9.5 | 16.1 | 3.2 | 0.6 | 0.4 |
| | 2 | 9.2 | 15.8 | 3.3 | 0.5 | 0.5 |
| | 3 | 9.6 | 17.4 | 2.4 | 0.5 | 0.4 |

All within the gates (open plus first frame at most 45.7 ms against 300 ms; cycle at most 3.9 ms against 50 ms;
scroll and caret at most 1.0 ms against 16 ms), and no slower than plan 2's figures.

## Editing (Task 20)

2026-11-19, release build on Windows (`tools/run-windows.sh --build`, then `tools/run-windows.sh app --root ROOT --timing FILE`),
three runs per file and root. Scratch copies only (the largest corpus file,
1,870,261 bytes, and `journal.org` from `gen-fixtures`); nothing in `~/org` or the Windows org folder was written. New column
`typing`: median of 20 keystrokes inserted in the timing buffer (SHOW ALL, the frame drawn on the spot after each). Budget 16 ms.
Scratch roots: `C:\Users\<user>\emacsnext-scratch\check` and `\\wsl.localhost\<distro>\home\<user>\emacsnext-scratch\check`.
All figures in ms.

| File | Root | Run | open | first frame | global cycle | scroll page | caret move | typing |
|---|---|---|---|---|---|---|---|---|
| Largest corpus file | `C:\` | 1 | 15.2 | 34.0 | 5.7 | 1.0 | 1.0 | 1.1 |
| | | 2 | 13.8 | 27.7 | 5.8 | 1.2 | 0.7 | 1.2 |
| | | 3 | 13.5 | 26.1 | 5.0 | 1.1 | 0.8 | 1.3 |
| | `\\wsl.localhost` | 1 | 34.1 | 22.8 | 4.3 | 0.8 | 0.9 | 0.9 |
| | | 2 | 35.5 | 21.8 | 4.7 | 1.0 | 0.8 | 1.1 |
| | | 3 | 32.8 | 39.8 | 4.7 | 0.9 | 0.8 | 1.0 |
| `journal.org` | `C:\` | 1 | 35.0 | 33.3 | 11.0 | 1.2 | 1.2 | 2.1 |
| | | 2 | 30.9 | 26.6 | 8.9 | 0.6 | 0.6 | 1.6 |
| | | 3 | 27.3 | 23.5 | 8.8 | 0.9 | 0.8 | 1.4 |
| | `\\wsl.localhost` | 1 | 68.7 | 25.4 | 8.6 | 1.0 | 0.9 | 1.6 |
| | | 2 | 58.2 | 23.2 | 8.5 | 1.0 | 0.7 | 1.4 |
| | | 3 | 55.8 | 22.6 | 7.4 | 0.7 | 0.7 | 1.0 |

Typing medians are at most 2.1 ms against the 16 ms budget; every other figure is in line with plan 2 and 3. The
interactive visual check (IME, Emacs keys, conflicts, locks, autosave, TODO) is the user's (Task 20 Step 5).

## Index with plain stamps (plan 7, Task 2)

2026-11-22, Linux release build, `cargo test --release -p org-index --test entry_agenda -- --ignored --nocapture`
(`index_time_budget`). Fixture: 300 `org-fixtures` journal files of about 100 KB (30 MB), a `SCHEDULED:` line under every
heading and a plain `<...>` stamp under every fifth. Full scan, best of 3 per run, six runs. The index now also parses each
heading's planning line, its priority and done state in both columns; the column below is what `plain_stamps` adds.

| Run | without plain stamps (ms) | with (ms) | ratio |
|---|---|---|---|
| 1 | 38.8 | 42.7 | 1.10 |
| 2 | 38.3 | 40.3 | 1.05 |
| 3 | 39.4 | 38.2 | 0.97 |
| 4 | 39.9 | 44.3 | 1.11 |
| 5 | 39.4 | 39.1 | 0.99 |
| 6 | 38.6 | 40.3 | 1.04 |

Median ratio 1.05 (0.97 to 1.11), inside the 10% budget (the test allows 25% against noise), so the
`agenda_plain_timestamps` setting defaults to `true`. A section with no `<` costs one byte search, and one without a `#+`
line skips `timestamps_in`'s block handling.

## Agenda and capture

Windows timings: pending (Task 15 step 3)

## Motion

Plan 8, Task 10. Windows timings (Task 10 step 4), motion `full` unless said:

| Measure | Windows |
|---|---|
| Idle CPU, overlay closed | pending |
| Idle CPU, overlay open | pending |
| Fold of the largest subtree, motion on | pending |
| Fold of the largest subtree, motion off | pending |

## Panes

Plan 10, Task 11.

Two views of one buffer, 2026-11-26, release, Linux (WSL2), `two_views_typing_budget` (`crates/en-editor/tests/it/perf.rs`,
headless): both views of `journal(3_500_000, 7)` drawn, 200 keystrokes inserted in one view. Median 0.8 ms per keystroke
against the 16 ms budget.

Windows timings (Task 11 step 3):

| Measure | Windows |
|---|---|
| Typing with two views of `journal.org` | pending |
| `ctrl-x 3` on `journal.org` | pending |

## Export

Plan 11, Task 11. 2026-11-27, release builds on the machine above: Linux under WSL2 (cargo-nextest) and Windows
`x86_64-pc-windows-msvc` (Windows `cargo.exe` from the WSL tree, headless). Other builds were running at times. `en-app`'s other
integration test modules use `std::os::unix` and do not compile on Windows, so its Windows figures were taken with
`tests/it/main.rs` cut to `mod export_preview;` for the run (not committed).

### Size and link time when Typst came in (Task 2 Step 0, from issue #284)

Measured with a temporary `en-app` dependency on `org-export`, before it had a World, fonts or export code.

| Measure | before | after | change |
|---|---|---|---|
| Linux release `en-app` (line tables, unstripped) | 368,434,152 B | 541,218,488 B | +172.8 MB |
| Windows release `en-app.exe` | 37,244,928 B | 66,091,008 B | +28.8 MB |
| `cargo test --workspace --no-run` after touching `en-app/src/lib.rs` (relink) | 6.5 s | 7.4 s | +0.9 s |
| Windows `run-windows.sh --build` | 1 m 21 s (incremental) | 4 m 16 s (compiles Typst) | |

### Exe size with the fonts

Windows `en-app.exe` from `tools/run-windows.sh --build`: **80,058,368 B**. The 12 embedded export TTFs are 2,885,432 B of it.
The licence files, one OFL text per family and Typst's Apache licence among them, sit in `licenses\` next to the exe.

With the batch-2 templates (Task 15, 2026-12-01, after main's merge): **80,128,512 B**. No font was added; the embedded export
TTFs and the licence files are as above.

### `pdf_compile_budget`

300 KB of `journal` (299,959 bytes), compiled and page 0 drawn at 1.5 px/pt; median of 3, Typst's cache cleared before each.
Budget 1,500 ms per template (judged on Linux).

| Template | pages | Linux (ms) | Windows (ms) |
|---|---|---|---|
| Document | 189 | 411 | 409 |
| Article | 263 | 398 | 382 |
| Novel | 235 | 338 | 288 |
| Standard manuscript | 298 | 340 | 320 |
| Resume, classic | 100 | 358 | 337 |

### `novel_retypeset_time`

`novel(100_000, 1)` in Novel, 277 pages. Budget 10 s. The test compiles three times in one process, so Typst's cache serves the
second and third: its "median" is the repeat of an unchanged document, and **cold** (the first compile) is the figure that counts.

| | cold (ms, three processes) | repeat median (ms) |
|---|---|---|
| Linux | 513, 545, 570 | 10 to 13 |
| Windows | 275, 251, 253 | 10 to 11 |

### Time to the first reader page

A headless `en-app` test (not committed): from running the preview command until the app is idle, which is the snapshot, the
compile and the rasters of the 3 pages in and beside the view. No window, GPU upload or paint. Three opens per process, Typst's
cache cleared before each; the first also loads the fonts.

| Source | Linux median / first (ms) | Windows median / first (ms) |
|---|---|---|
| `novel(100_000, 1)`, 608,167 bytes, Novel, 277 pages | 477 / 578 | 251 / 275 |
| `journal(50_000, 7)`, 50,523 bytes, Document, 32 pages | 92 / 119 | 89 / 113 |

### Typing with the reader open

`typing_with_preview_open_keeps_budget`: `journal(3_500_000, 7)` unfolded, reader open and compiled; median of 20 keystrokes,
three runs. Budget 16 ms.

| | run 1 | run 2 | run 3 |
|---|---|---|---|
| Linux (ms) | 1.4 | 1.3 | 1.3 |
| Windows (ms) | 1.3 | 1.4 | 1.4 |

The time to a visible page and the typing feel in the real Windows window: pending Windows check.
