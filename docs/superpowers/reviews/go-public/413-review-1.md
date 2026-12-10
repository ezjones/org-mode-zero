# Review of #413 (scrub personal paths), round 1

Diff: `git diff 7e7e5b1 HEAD` on `loop/go-public` (commits 0f450ec, 5727429, 5de3465).

Bar: blocking = breaks behaviour or tests, or weakens the write guard (a protected folder that
was refused before and is now allowed on this machine, or a test that no longer proves the guard).
Everything else is a minor.

## What was checked

- `crates/org-index/src/protect.rs`: `FIXED` (two literal paths) replaced by
  `protected_roots_from(home, "/mnt")` = `<home>/org` + every existing
  `/mnt/<drive>/Users/<name>/Documents/org`; `$HOME/org` and `document_dir()/org` still added.
  On Linux/WSL on this machine the set equals the old one: `$HOME/org` and the one existing
  `/mnt/c/Users/<user>/Documents/org` (verified with `ls -d /mnt/*/Users/*/Documents/org`).
  Scanning every drive is a superset of the old `c` only. `key()`, `inside()`, `normalize()`
  are unchanged.
- `crates/en-cli/tests/it/protected.rs`: `bad()` produces the same 17 spellings as the old `BAD`
  on this machine (6 home/UNC/verbatim-UNC + 11 drive/case/`..`/verbatim-drive), `good()` the
  same 5. Symlink spellings: there was no symlink case in this file before either; unchanged,
  not weakened.
- `en-cli/tests/it/index.rs`, `org-store/tests/it/{store,export,pair,rename}.rs`,
  `en-app/tests/it/settings.rs`: the probes now use `$HOME` and the scanned Windows folders; on
  this machine they probe the same paths as before.
- New `org-index/tests/it/protect.rs`: tempdir mnt; `create_dir_all` lines marked
  `// gate: allowed`.
- `tools/gate.sh`, `tools/loop.conf`: `bash -n` passes; `WORKTREE_SETUP` resolves to the main
  checkout's `reference` folder from a worktree (checked).
- Tests: `cargo nextest run --profile task -p org-index -p en-cli -p org-store` (120 passed)
  and `-p org-core -p org-view -p en-app` (1296 passed).
- No personal string is added by any `+` line of the diff (grep for the user name, home path,
  distro name, the Emacs config path and the old app name).

## Findings

### Blocking

1. **The Windows build no longer protects the WSL `~/org` folder spelled over UNC.**
   The old `FIXED` held the literal Linux path `/home/<user>/org`, which `check_not_protected`
   also applied in the Windows exe: `\\wsl.localhost\<distro>\home\<user>\org\x` keys to
   `/home/<user>/org/x` and was refused. In the Windows exe now:
   - `dirs::home_dir()` is `C:\Users\<user>`, which keys to `/mnt/c/users/<user>/org`.
   - `HOME` is normally unset.
   - `Path::new("/mnt")` is `\mnt` on the current drive, which has nothing to list.
   - `document_dir()/org` is the Windows Documents folder.

   So no protected key is `/home/<user>/org` any more, and that spelling now passes. Doors this
   opens on this machine (CLAUDE.md's "Launch on Windows" documents both runs):
   - `en-cli gen-fixtures <UNC path into the WSL org folder>\<new empty dir>`. It passes
     `extra = &[]`, so the out-dir check is passed and the CLI writes fixtures into the user's
     notes.
   - `en-cli index --cache-dir` and the app's `--data-dir` into that folder, unless it is also
     the indexed root.

   The gate only builds Windows and runs no Windows tests, which is why nothing failed.
   Suggested fix, naming no one: after `key()`, treat a path as protected when its key is
   inside `/home/<one component>/org`. That is a pattern check in `check_not_protected`, or a
   root list built from the keys. Add one `protected.rs` case with a fake user name
   (`\\wsl.localhost\Distro\home\someone\org\x`) that is refused regardless of `$HOME`.

### Minors

1. The drive-letter, verbatim-drive, case-fold and `..` spellings in `protected.rs` (and the
   Windows probes in `store.rs` and `index.rs`) run only when some
   `/mnt/c/Users/*/Documents/org` exists. On any other machine they are skipped silently, so
   there the tests no longer prove those spellings are refused. A filesystem-free test would
   fix that: a `key()`-level test, or `check_not_protected` with the folder passed as `extra`.
2. Every `check_not_protected` call now lists `/mnt/*/Users`. Drives `p`, `w` and `x` exist
   here, and if one is a disconnected network mount the listing can stall. This affects every
   guarded save under `EMACSNEXT_WRITE_GUARD`, and `AppData::new`. Consider computing the roots
   once (`OnceLock`).
3. `tools/gate.sh` corpus scans only `/mnt/c/Users/*`, while the guard scans every drive. This
   is harmless; it is noted only for consistency.
4. On Linux the old `/home/<user>/org` was protected even when `$HOME` was pointed elsewhere.
   Now only `dirs::home_dir()` and `$HOME` count, and on Linux both read `$HOME`. No test or
   tool in the repo runs the binaries with a changed `$HOME` (the Emacs goldens and
   `test-cargo-shim.sh` do, but neither runs our guard). The fix for blocking 1 covers this too.
5. `crates/en-cli/tests/it/protected.rs`: `windows_user()` takes the first user that has the
   folder, in `read_dir` order. With several such users only one is probed. That is fine on
   this machine.

Verdict: CHANGES REQUIRED

## Fix check (blocking 1)

Fix: 2d1bcaf (test, red first) and 2cc7094 (`in_any_home_org` in `protect.rs`).

- `check_not_protected` now refuses any path whose key (raw spelling or normalized) is
  `/home/<one component>/org` or below. This check runs before the root list and does not
  depend on `$HOME`, `home_dir()` or `/mnt`.
- `key()` maps `\\wsl.localhost\<distro>\...` and `\\wsl$\<distro>\...` to the Linux path.
- On Windows the key is lowercased, so case variants match too. The Windows exe therefore
  refuses the UNC spelling again, and the old guard set is restored.
- This also closes minor 4: a changed `$HOME` on Linux is covered.
- The new test `wsl_home_org_is_refused_for_any_user_and_home` uses a fake user name that
  differs from the running user. Each of these spellings is refused regardless of `$HOME`,
  which proves the finding:
  - plain `/home/someone/org`
  - plain `/home/someone/org/x`
  - the `\\wsl.localhost` UNC spelling
  - the `\\wsl$` UNC spelling
- Its allowed cases are `org-notes`, `orgx`, a nested `sub/org` and a deeper `/home/a/b/org`.
  They show the pattern is exact to one component.
- `cargo nextest run --profile task -p org-index -p en-cli -p org-store`: 121 passed.
- Minor, not blocking: the error names the matched key, not a root. The message still reads
  "refusing ... inside /home/<user>/org/...".

Verdict: APPROVED
