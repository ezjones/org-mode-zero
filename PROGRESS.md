# Org Mode Zero progress

## Resume here — 2026-12-10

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
- **Released:** v0.1.3 (pre-release, 2026-12-13) is published: Windows zip and Linux tarball from
  `tools/release.sh`, plus the AppImage and dmg from the hand-started GitHub workflows (`linux-appimage`,
  `macos-build`), attached with `gh release upload`; `SHA256SUMS` lists all four. The site shows it.
  v0.1.0, v0.1.1 and v0.1.2 stay up.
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
