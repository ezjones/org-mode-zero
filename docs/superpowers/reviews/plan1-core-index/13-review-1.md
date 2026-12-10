CHANGES REQUIRED

# Review: Plan 1 whole branch `loop/plan1-core-index`, `git diff main...HEAD`

Bar: a finding blocks only if it breaks behaviour or tests, or breaks the plan's safety boundary. The boundary
is: no byte outside a splice changes, nothing writes outside `cache.rs` and fixture generation, and nothing
writes into `~/org` or the Windows org folder. Everything else is a minor. The minors of
`11-review-1.md` are known and are not repeated here.

## Blocking

1. **The en-cli refusal guard can be bypassed on the case-insensitive `/mnt/c` mount, and the Windows exe has
   no guard for the org folders.**
   - `check_cache_dir` (`crates/en-cli/src/index.rs:47`) and `check_out_dir` (`crates/en-cli/src/gen.rs:32`)
     compare paths with `Path::starts_with`, which is case-sensitive. `normalize` does not fold case:
     `realpath /mnt/c/users/<user>/documents/org` returns the lowercase spelling as given.
   - drvfs is case-insensitive, so `/mnt/c/users/<user>/documents/org/x` is inside the protected folder, but the
     guard does not catch it. Checked with a scratch probe that calls only the two pure functions on
     paths that do not exist (it never runs `index` or `gen-fixtures`):
     - `/mnt/c/Users/<user>/Documents/org/zz-probe`: `Err` from both (correct).
     - `/mnt/c/users/<user>/documents/org/zz-probe`: `Ok(())` from both.
     - `/mnt/c/Users/<user>/documents/ORG/zz-probe`: `Ok(())` from both.
   - So `en-cli index <root> --cache-dir /mnt/c/users/<user>/documents/org/c` writes `index-*.json` into the
     Windows org folder. An empty or missing `gen-fixtures /mnt/c/users/<user>/documents/org/sub` writes the
     fixtures there. Both break the Global Constraint "en-cli refuses a `--cache-dir` or `gen-fixtures`
     out-dir inside ... `/mnt/c/Users/<user>/Documents/org`" and the boundary "nothing writes into the Windows
     org folder". The default cache dir is safe, but a typed path is exactly the case the guard exists for.
   - Same finding, Windows exe (shipped by Task 11): `PROTECTED` holds only the WSL spelling, and `HOME` is
     usually unset on Windows. The exe therefore does not refuse:
     - `--cache-dir C:\Users\<user>\Documents\org\...`
     - `\\wsl.localhost\<distro>\home\<user>\org\...`

     The one exception is a cache dir inside the root being indexed. NTFS is also case-insensitive. This is
     new: 11-review-1 #11 covers only an unset `HOME` on Linux.
   - Fix direction:
     - Compare components case-insensitively (ASCII fold is enough) when the protected path is under
       `/mnt/<drive>/`, and always on `cfg(windows)`.
     - Add the native forms to the protected list: `dirs::document_dir()/org`, `dirs::home_dir()/org`, and
       `C:\Users\<user>\Documents\org` on Windows.
     - Share one helper between `check_cache_dir` and `check_out_dir`.
     - Add case-variant paths to `index_refuses_cache_dir_inside_root_or_org_folders` (see minor 3 on making
       that test safe first).

## Minor findings (ledger, none blocking)

1. **The watcher's hint fires at the first event of a save, which is often too early.**
   - notify maps `IN_CLOSE_WRITE` to `EventKind::Access(Close(Write))` (`notify-8.2.2/src/inotify.rs:325`).
     `watch.rs:26` drops every `Access(_)`, so the "write finished" event never arrives.
   - The debounce is leading-edge. It holds a single `last` slot, so it collapses only back-to-back events
     for the same path, and it drops later events within 100 ms of the one it sent.
   - Result: a save whose events all fall within 100 ms gives one hint, at the first event:
     - For an Emacs save with backup by rename, that event is the rename of `a.org` to `a.org~`, when
       `a.org` does not exist yet.
     - For a truncate-then-write save, it is the truncate.

     A plan 2 consumer that calls `update_file` on the hint would drop the file or index empty or partial
     text, and no follow-up hint comes.
   - The plan calls the watcher a hint only (the focus and before-write checks are the guarantee), so this is
     not blocking. Before plan 2 wires it to `update_file`, use a trailing-edge debounce (emit after 100 ms of
     quiet for that path, per path), or keep `Access(Close(Write))`.
2. **A last line ending in a bare `\r` (no `\n`) keeps the `\r` in the title.** `parse_outline` strips `\r`
   only when a `\n` follows. With `"* Title :tag:\r"` the title is `"Title :tag:\r"` and `tags` is `None`
   (probe). `line_bounds` has the same rule. This needs a file that ends in a CR, which is rare. If an op
   later adds a newline after that line, `swap` gives `\r\r\n`. Treat a trailing `\r` at EOF as part of the
   line ending.
3. **The refusal test would write into the real org folders if the guard ever regressed.**
   `crates/en-cli/tests/index.rs:42-43` runs the real binary with `--cache-dir ~/org/.cache-test` and
   `/mnt/c/Users/<user>/Documents/org/.cache-test`. With a broken guard, the test itself would create those
   folders and write a cache file there before it fails. Test the pure `check_cache_dir` and `check_out_dir`
   on these paths, and keep the binary test to tempdir paths. Or have the test fail if those directories
   exist after the run.
4. **`cycle_todo` removes only spaces after the keyword, not tabs** (`ops/todo.rs:22`). `* DONE\tx` becomes
   `* \tx`, which is still a valid headline, so cosmetic only.
5. **Settings inside an unclosed `#+begin_` block.** `file_settings` skips everything after a `#+begin_...`
   that has no `#+end_`, so a broken block early in a file hides later `#+TODO:` and `#+TITLE:` lines. Org
   would still read them. Rare, and only the settings are affected.

## Checked

- Quick gate (`tools/gate.sh`, logs in `/tmp/en-review-gate`): build, 93 tests pass, fs-write grep clean.
  Ignored parse budget: median 9.12 ms (budget 20 ms). The only `#[ignore]` is `org-core/tests/perf.rs`, and
  it writes nothing.
- Corpus, read only: `en-cli check ~/org /mnt/c/Users/<user>/Documents/org` gives 1077 files, 42997 headlines,
  0 failures and 0 skipped.
- Fuzz probe, scratch crate in `/tmp`, nothing in the repo: 20,000 random files mixing LF and CRLF, optional
  BOM, optional final newline, and lines covering headlines, look-alikes (`*bold*`, ` * ind`, `*\tTab`,
  `***`), planning, drawers and multibyte text. 436,848 op runs covered promote, demote, both subtree forms,
  move up and down, insert_heading, delete, cycle_todo, refile to every heading and to FileTop, and
  extract + insert_subtree across LF and CRLF documents. No panics and no violations of:
  - The BOM is still at the start, and the BOM count is unchanged.
  - No bare LF appears in a CRLF file.
  - The headline count is kept, so no lines were glued.
  - The multiset of lines is kept for move, refile and relevel.
  - The caret is in range and on a char boundary.
  - insert_subtree converts newlines to the destination's style.
- Splices: every op returns splices over the source text. `apply_splices` copies everything outside them
  verbatim and panics on a real overlap.
  - Refile can never overlap: the target is outside `[idx, subtree_end_idx)`, so the insert point falls
    before the removal, at its start, or at or after its end.
  - Adjacent same-level siblings satisfy `a.subtree_end == b.line_start`, so `swap` replaces exactly
    `a ++ b`.
- Sibling rule, no depth cap, `usize` levels, BOM offset 3, and CRLF detection from the first line after the
  BOM all match the Global Constraints. `org-core` has no normal dependencies. Every crate has
  `publish = false`, and there is no LICENSE file.
- Writes: the only non-test writes are in `cache.rs` and `gen.rs`. Test writes go to tempdirs and are marked
  `// gate: allowed`. `en-cli check`, the index walk and the watcher only read.
- `docs/perf.md`: the cached run on the WSL path via the Windows exe took 445-485 ms in process and
  1.4-1.6 s wall. That is under the 2 s target, and it is recorded.

## Fix check (`git diff 0e091f4..HEAD`): CHANGES REQUIRED

The fix closes the bypass from Blocking 1 on Linux. `crates/en-cli/src/protect.rs` folds case under
`/mnt/<drive>`, maps `C:\` and `\\wsl.localhost\` / `\\wsl$\` spellings to their Linux form, and is shared
by both checks. A probe calling only the pure functions confirmed it: the lowercase and `ORG` variants of
`/mnt/c/.../org/zz` are now refused, and `~/orgx` and `/tmp` are still allowed. The gate passes
with 97 tests, and `crates/en-cli/tests/protected.rs` only calls the pure functions.

1. **Blocking (regression): a relative root now refuses every cache dir.**
   - `key()` maps a relative raw path through `"/" + parts`. A root of `.`, `./` or `..` becomes `/`, and
     every path is `inside("/")`.
   - Reproduced end to end in a `/tmp` tempdir: `en-cli index . --cache-dir /tmp/x` prints
     `en-cli: refusing to write cache inside .` and exits 2. The default cache dir is refused the same way.
     Before the fix, this command worked.
   - Other relative spellings are keyed as if they started at `/`. `notes` becomes `/notes`, which would
     wrongly protect a real `/notes`.
   - Fix: key only absolute, drive or UNC raw spellings. For relative inputs, rely on `normalize(p)`, which
     already makes them absolute.
   - Add `check_cache_dir(<abs dir>, Path::new("."))` returns `Ok` to `tests/protected.rs`.
2. **Blocking (Windows exe): the normalized form never matches.**
   - On Windows, `normalize` ends in `canonicalize`, which returns extended-length paths: `\\?\C:\...`, or
     `\\?\UNC\wsl.localhost\...` for a UNC path. std documents this behaviour. I did not run it on Windows.
   - `key()` does not strip `//?/` or `//?/UNC/`, so it maps `\\?\C:\...` to `/?/c:/...`, which never
     equals a protected key.
   - So on the exe only the raw absolute spelling protects. A relative path is not refused: for example,
     `cd C:\Users\<user>\Documents` and then `en-cli.exe gen-fixtures org\new`, or a `--cache-dir` the same
     way. Nor is a path through a junction or symlink.
   - Fix: in `key()`, after the `\` to `/` replace, strip a leading `//?/UNC/` (then handle what remains
     as `//<server>/...`) or `//?/`. Add a test that `\\?\C:\Users\<user>\Documents\org\x` and
     `\\?\UNC\wsl.localhost\<distro>\home\<user>\org\x` are refused.

Minor: `~/org` is now hard-coded in `FIXED`, next to the `HOME` and `dirs::home_dir()` entries. That
is harmless, but it is user-specific in the same way as the existing Windows path.

## Fix check 2 (`git diff 7f761bc..HEAD`): APPROVED

Both items from the first fix check are closed, and nothing regressed. The gate passes with 98 tests.

1. **Relative roots: closed.** A relative raw spelling is no longer keyed; only its normalized absolute form
   is.
   - Pure-function probe: the default cache dir with root `.`, `./`, `..` or `notes` is `Ok`.
   - The guard still protects the root itself. With cwd `/tmp` and root `.`, a cache of `/tmp/sub` or a
     relative `sub` is refused.
   - End to end in a `/tmp` tempdir: `en-cli index . --cache-dir /tmp/x` prints
     `files 1 parsed 1 cached 0` and exits 0. `en-cli index ..` with that same cache dir is refused, which is
     correct because `..` is `/tmp`.
2. **Verbatim prefixes: closed.** `key()` strips `\\?\UNC\` (case-insensitive) and `\\?\` before it maps
   drives and `wsl.localhost` / `wsl$` paths. A probe on Linux checked these spellings:

   | Path | Result |
   |---|---|
   | `\\?\C:\Users\<user>\Documents\org\x` | refused |
   | `\\?\c:\users\USER\documents\ORG` | refused |
   | `\\?\UNC\wsl.localhost\...\home\<user>\org\x` | refused |
   | `\\?\unc\wsl$\...\home\<user>\org` | refused |
   | `\\?\C:\Users\<user>\Documents\other` | allowed |

   Relative `org/zz` and `ORG/zz` from `/mnt/c/Users/<user>/Documents` are refused. I did not run the guard on
   Windows itself; that check follows from how `key()` maps these spellings.
