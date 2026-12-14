# Org Mode Zero progress

## Resume here — 2026-12-14 13:58

- **Next action (finish v0.1.4 release):** check GitHub Actions run `49365458568` (`macos-build` on `main`, commit `5736077`). Once it succeeds (or re-dispatch if the macOS runner queue timed out again), download `orgzero-0.1.4-macos-arm64.dmg` into `~/.cache/emacsnext/target/dist/v0.1.4/`, upload it to release `v0.1.4`, regenerate & upload `SHA256SUMS` covering all four archives (`windows-x64.zip`, `linux-x64.tar.gz`, `linux-x64.AppImage`, `macos-arm64.dmg`), update `website/index.html` + `website/app.js` to `v0.1.4`, update this file, commit & push, and close/comment on `ezjones/org-mode-zero#2` with the `v0.1.4` link.
- **v0.1.4 release state (in progress on `main` at `5736077`):**
  - `b0c95fa`: fixed #2 (`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` in `crates/en-app/src/main.rs`; `orgzero.exe` verified `Windows GUI`, `orgzero-cli.exe` stays `Windows CUI`). Replied on `#2` (still open until `v0.1.4` finishes).
  - `5736077`: bumped `en-app` / `en-cli` / `Cargo.lock` to `0.1.4` and added `docs/releases/v0.1.4.md`; gate passed at `5736077`.
  - Release `v0.1.4` (pre-release) is published on GitHub with `orgzero-0.1.4-windows-x64.zip`, `orgzero-0.1.4-linux-x64.tar.gz`, `orgzero-0.1.4-linux-x64.AppImage` (from run `49362259171`), and the initial 2-file `SHA256SUMS`. Still waiting on `macos-build` run `49365458568` (first run `49362266099` timed out queued after 15 min).
  - Note for WSL Windows builds: pass a live `/run/WSL/*_interop` socket and redirect stdin/stdout off the PTY (`< /dev/null 2>&1 | cat`) so `cargo.exe` doesn't stall.
- **History was squashed on 2026-12-10** (user's decision, for privacy): the GitHub repo starts again from one
  commit of the scrubbed tree (the old repo was deleted and made again). Old commits, old `loop/*` branches and
  the old issues must never reach GitHub.
  - The local checkout still holds the old history on its old branches and worktrees, and nothing stops a
    push of one: push only branches that start from the squash commit.
  - The old issues and comments are saved, private and untracked, in `.superpowers/archive-2026-12-10/`.
  - Before anything is committed: no real note name, heading, folder path, user name or machine name in code,
    tests, docs or issues. Test data is made up.
- **In this tree:** `loop/go-public` with main merged (rename to orgsidian, GPL-3.0-or-later, the public README,
  `docs/demo`, demo scripts) plus the last scrub. Quick gate passed on it.
- **Release builds** remap the home folder (`tools/release.sh`, `tools/run-windows.sh --build`), and `release.sh`
  fails when a packed binary names a build-machine path. The Linux build is checked; the Windows build is not yet.
- **Public since 2026-12-10:** `ezjones/org-mode-zero` is public (GPL-3.0-or-later). The site in `website/` is
  served by GitHub Pages at https://ezjones.github.io/org-mode-zero/ (`.github/workflows/pages.yml` deploys on a push
  that touches `website/`). Everything pushed is public at once: scan before pushing.
- **Renamed 2026-12-10:** the product is Org Mode Zero ("Same taste, zero Emacs"; a soda parody the user chose).
  Repo `ezjones/org-mode-zero`, binary `orgzero` / `orgzero-cli`, app data folder `orgzero/` (renamed once from
  `orgsidian/` or `emacsnext/`). Naming notes and the original images are local only, in `.superpowers/`.
- **Released:** v0.1.3 (pre-release, 2026-12-13) is published and shown on the site; v0.1.4 (pre-release,
  2026-12-14) is published with Windows zip, Linux tarball, and AppImage — waiting only on macOS `.dmg`, final
  `SHA256SUMS`, and the website update. v0.1.0, v0.1.1 and v0.1.2 stay up.
- **AppImage catalog:** a bot proposed the app (AppImage/appimage.github.io#13426). v0.1.1 failed their test
  (`libxkbcommon-x11` missing; then a black window on Ubuntu 22.04 with no GPU); v0.1.2 fixed both, but its
  `/retest` counted no window because the app set no window class. Fixed in v0.1.3 (every window sets the
  `orgzero` class); ready for `/retest`.
- **Not done:** the tarball has the same two Linux problems (only the AppImage carries the fix); the bundled
  libxkbcommon logs a few Compose errors on newer distros; the dmg has never been opened on a real Mac;
  `ezjones/orgsidian-releases` still exists and is unused; the old open issues worth keeping are not re-filed
  (backup in `.superpowers/archive-2026-12-10/`); three deleted ad images are still in public history.
- **Old unmerged worktrees** (old history, local only): `inline-images`, `plan8-motion`, `plan9-views`,
  `quality-gates`. To continue one, re-apply its diff on the new main; never push the old branch.
- **Standing user rules:** loops never stop for checks; merge + push once the gate passes; clean up worktrees and
  caches as they finish; Windows checks use a scratch folder, never the real notes.
