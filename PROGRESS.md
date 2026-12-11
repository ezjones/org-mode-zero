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
- **Released:** v0.1.1 (pre-release, 2026-12-10) is published: Windows zip and Linux tarball from
  `tools/release.sh`, plus `orgzero-0.1.1-linux-x64.AppImage` and `orgzero-0.1.1-macos-arm64.dmg`, which are built
  by hand-started GitHub workflows (`linux-appimage`, `macos-build`), downloaded, checked for build-machine paths
  and attached with `gh release upload`; `SHA256SUMS` lists all four. v0.1.0 stays up.
- **Not done:** v0.1.1's AppImage and dmg carry `licenses/` but not `THIRD-PARTY-LICENSES.txt` (the workflows add
  it from the next build on); the AppImage's GUI was started only on the hidden X11 screen; the dmg has never
  been opened on a real Mac; `ezjones/orgsidian-releases` still exists and is unused; the old open issues worth
  keeping are not re-filed (backup in `.superpowers/archive-2026-12-10/`); three deleted ad images are still in
  public history.
- **Old unmerged worktrees** (old history, local only): `inline-images`, `plan8-motion`, `plan9-views`,
  `quality-gates`. To continue one, re-apply its diff on the new main; never push the old branch.
- **Standing user rules:** loops never stop for checks; merge + push once the gate passes; clean up worktrees and
  caches as they finish; Windows checks use a scratch folder, never the real notes.
