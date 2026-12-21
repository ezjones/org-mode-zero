# Command-line tool (`orgzero-cli`)

`orgzero-cli` ships beside the desktop app. Use it to check `.org` folders without modifying them,
warm the index cache, benchmark parsing and search on your own files, or generate synthetic test
fixtures.

## How to run it

| System | Command |
|---|---|
| **Linux (AppImage)** | `./orgzero-<version>-linux-x64.AppImage --cli <subcommand> ...` (`--cli` must be the first argument) |
| **Linux (tarball)** | `./orgzero-cli <subcommand> ...` |
| **Windows (zip)** | `orgzero-cli.exe <subcommand> ...` (console executable, beside `orgzero.exe`) |
| **macOS (.dmg)** | `"/Applications/Org Mode Zero.app/Contents/MacOS/orgzero-cli" <subcommand> ...` |
| **From source** | `cargo run --release -p en-cli -- <subcommand> ...` |

For launching the desktop app itself from a terminal, `orgzero` accepts:

```sh
orgzero [--root <dir>] [--data-dir <dir>] [FILE...]
```

`--root` opens that Org folder for the session, `--data-dir` overrides the app data folder (see
[settings.md](settings.md)), and any trailing file paths open as tabs.

## Subcommands

### `check <dir>...`

```sh
orgzero-cli check ~/notes
orgzero-cli check ~/notes ~/work-notes
```

Walks one or more folders recursively and checks every indexed `.org` file. Strictly read-only:
nothing on disk is created or modified.

For each UTF-8 `.org` file, `check`:

1. Parses the file with default settings and checks outline invariants (UTF-8 character boundaries,
   headline ordering, subtree nesting).
2. Compares the parsed headline offsets against an independent scan for lines starting with `* `.
3. Runs in-memory round-trip checks (`demote_subtree` followed by `promote_subtree`, and `move_up`
   followed by `move_down`) on up to 200 evenly spaced headlines per file, verifying that the text
   returns unchanged.

Files inside dot-folders (`.git`, `.stfolder`), Emacs lock files (`.#*`), Emacs autosaves (`#*#`),
backups (`*~`), and Org Mode Zero temp files (`*.emacsnext-tmp`) are ignored. Non-UTF-8 `.org`
files are skipped and counted in the summary.

Each failure prints as `<path>:<byte-offset>: <message>`, followed by a summary line:

```text
checked 42 files, 1280 headlines, 0 failures, 0 skipped (non-UTF-8)
```

### `index <dir> [--cache-dir <dir>] [--no-cache]`

```sh
orgzero-cli index ~/notes
orgzero-cli index ~/notes --cache-dir /tmp/orgzero-cache
orgzero-cli index ~/notes --no-cache
```

Walks `<dir>` (without following symlinks), loads any valid index cache (`index-<hash>.json`),
re-parses only files whose size or modification time changed, and saves the updated cache.

| Flag | Effect |
|---|---|
| `--cache-dir <dir>` | Read and write the index cache in `<dir>`. Defaults to the app data folder (`~/.local/share/orgzero` on Linux, `%LOCALAPPDATA%\orgzero` on Windows, `~/Library/Application Support/orgzero` on macOS). |
| `--no-cache` | Skip reading and writing the cache (always does a cold index). Cannot be combined with `--cache-dir`. |

Output:

```text
files 42 parsed 3 cached 39 in 14 ms
```

If writing the cache fails (for example, on a read-only filesystem), `orgzero-cli` prints a warning
to stderr (`en-cli: cache not saved: ...`) and still exits `0`.

### `bench <file>`

```sh
orgzero-cli bench ~/notes/journal.org
```

Reads `<file>` as UTF-8, runs the parser 20 times, and prints the median parse time:

```text
parse median 3.70 ms over 20 runs
```

### `bench-view <file>`

```sh
orgzero-cli bench-view ~/notes/journal.org
```

Reads `<file>` and measures 20-run medians for line classification, row building, global fold
cycling, and styling a cold 60-row viewport from the middle of the file:

```text
classify 1.40 ms, rows 0.85 ms, global cycle 5.40 ms, viewport 0.42 ms
```

### `bench-search <root> <query>...`

```sh
orgzero-cli bench-search ~/notes "project" "deadline"
```

Indexes `<root>` without reading a cache, builds the in-memory full-text search corpus, reports its
size and approximate resident memory, and runs each query 9 times:

```text
corpus 42 files 1.8 MB in 19 ms
resident ~4 MB
"project": 28 hits, median 0.9 ms of 9
"deadline": 11 hits, median 0.6 ms of 9
```

### `gen-fixtures <out-dir>`

```sh
orgzero-cli gen-fixtures /tmp/orgzero-fixtures
```

Generates a deterministic ~3.5 MB synthetic `journal.org` and a set of edge-case `.org` files in
`<out-dir>` for testing or benchmarking. Creates `<out-dir>` if it does not exist.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success (`check` found 0 failures, or the subcommand completed normally). |
| `1` | `check` found one or more failures. |
| `2` | Usage error, unreadable path, I/O error, or a safety guard refusal (error written to stderr). |

## Safety guards

- `check`, `bench`, `bench-view`, and `bench-search` never write to disk.
- `index --cache-dir` refuses any cache folder inside (or equal to) the indexed `<dir>` or a
  protected Org folder (`~/org`, `~/Documents/org`, `/home/*/org`, and Windows/WSL/UNC spellings of
  `Documents/org` on mounted drives).
- `gen-fixtures` refuses protected Org folders and refuses any existing directory that is not empty.

## Scripting examples

Verify a notes repository in a Git pre-commit hook or CI step:

```sh
#!/bin/sh
set -eu
orgzero-cli check "$HOME/notes"
```

Warm the app's index cache after a background sync or `git pull`:

```sh
git -C ~/notes pull --ff-only
orgzero-cli index ~/notes
```

Run `check` directly through the Linux AppImage without extracting it:

```sh
./orgzero-0.1.5-linux-x64.AppImage --cli check ~/notes
```

Generate a throwaway corpus and benchmark search on it:

```sh
orgzero-cli gen-fixtures /tmp/orgzero-bench
orgzero-cli bench-search /tmp/orgzero-bench "garden" "meeting"
```
