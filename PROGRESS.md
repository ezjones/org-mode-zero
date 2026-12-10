# orgsidian progress

## Resume here — 2026-12-10

- **History was squashed on 2026-12-10** (user's decision, for privacy): the GitHub repo starts again from one
  commit of the scrubbed tree. Old commits, old `loop/*` branches and the old issues must never reach GitHub.
  - The local checkout still holds the old history on its old branches and worktrees, and nothing stops a
    push of one: push only branches that start from the squash commit.
  - The old issues and comments are saved, private and untracked, in `.superpowers/archive-2026-12-10/`.
  - Before anything is committed: no real note name, heading, folder path, user name or machine name in code,
    tests, docs or issues. Test data is made up.
- **In this tree:** `loop/go-public` with main merged (rename to orgsidian, GPL-3.0-or-later, the public README,
  `docs/demo`, demo scripts) plus the last scrub. Quick gate passed on it.
- **Release builds** remap the home folder (`tools/release.sh`, `tools/run-windows.sh --build`), and `release.sh`
  fails when a packed binary names a build-machine path. The Linux build is checked; the Windows build is not yet.
- **Not done:** v0.1.0 is not released (the website's download links point at it); the `website/` folder,
  `PRODUCT.md` and `DESIGN.md` are untracked in the main checkout; screenshots, the tour video and the full gate
  for go-public (old #417); whether the repo goes public.
- **Old unmerged worktrees** (old history, local only): `inline-images`, `plan8-motion`, `plan9-views`,
  `quality-gates`. To continue one, re-apply its diff on the new main; never push the old branch.
- **Standing user rules:** loops never stop for checks; merge + push once the gate passes; clean up worktrees and
  caches as they finish; Windows checks use a scratch folder, never the real notes.
