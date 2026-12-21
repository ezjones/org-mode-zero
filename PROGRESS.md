# Org Mode Zero progress

## Checkpoint — 2026-12-21 (Waves 1–4)

- **Wave 1 (Sync, CI/release & docs):** Added external folder-index refresh on focus and file changes, manual
  `file::reload` (`revert-buffer`) and `file::refresh_folder` (`refresh-folder`) commands, CI/release workflow
  improvements, and user documentation (`docs/user/settings.md`, `capture.md`, `syncing.md`, `cli.md`).
- **Wave 2 (`org-core` lossless ops):** Implemented splice-based tag editing (`set_tags`, `parse_tags_input`),
  property helpers (`heading_properties`, `document_property_keys`, `remove_property`), subtree archiving
  (`archive_subtree`, `ArchiveMeta`, `archive_rel_path`), and clocking (`clock_in`, `clock_out`, `clock_cancel`,
  `find_open_clock`, `heading_clock_minutes`).
- **Wave 3 (`en-app` refactor):** Split `workspace.rs` into 7 cohesive submodules under `crates/en-app/src/workspace/`.
- **Wave 4 (Tags, properties, archiving & clocking UI):** Wired interactive `org-set-tags` (`C-c C-q`),
  `org-set-property` (`C-c C-x p`), `org-delete-property` (`C-c C-x d`), target-first safe `org-archive-subtree`
  (`C-c C-x C-a` to `<file>_archive`), and `org-clock-in` / `org-clock-out` / `org-clock-cancel`
  (`C-c C-x C-i` / `C-o` / `C-q`) with a footer active-clock indicator, headless integration tests, and updated
  `README.md` parity and key tables.

## Resume here — 2026-12-15

- **v0.1.5 is out** (pre-release, 2026-12-15, commit `24940ff`), with all four downloads and a full `SHA256SUMS`:
  the window buttons stay in a narrow window (`title_bar::Room`), plus 0.1.4's console-window fix (#2).
  v0.1.4 never got a macOS `.dmg`, and won't.
- **macOS build:** start it with `gh workflow run macos-build -f runner=macos-15` (or `macos-26`). When GitHub has no
  Mac free, the job dies after 15 minutes ("not acquired by Runner"): use the other label. The `.dmg` step now names
  the image's size, since hdiutil's own guess ran out of space at random.
- Note for WSL Windows builds: pass a live `/run/WSL/*_interop` socket and redirect stdin/stdout off the PTY
  (`< /dev/null 2>&1 | cat`) so `cargo.exe` doesn't stall.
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
- **Released:** v0.1.5 (pre-release, 2026-12-15) is published and shown on the site. v0.1.0 to v0.1.4 stay up.
- **AppImage catalog:** a bot proposed the app (AppImage/appimage.github.io#13426). Its test passed with v0.1.3
  (2026-12-13); the pull request is still open, waiting on them.
- **Not done:** the tarball has the same two Linux problems (only the AppImage carries the fix); the bundled
  libxkbcommon logs a few Compose errors on newer distros; the dmg has never been opened on a real Mac;
  `ezjones/orgsidian-releases` still exists and is unused; the old open issues worth keeping are not re-filed
  (backup in `.superpowers/archive-2026-12-10/`); three deleted ad images are still in public history.
- **Old unmerged worktrees** (old history, local only): `inline-images`, `plan8-motion`, `plan9-views`,
  `quality-gates`. To continue one, re-apply its diff on the new main; never push the old branch.
- **Standing user rules:** loops never stop for checks; merge + push once the gate passes; clean up worktrees and
  caches as they finish; Windows checks use a scratch folder, never the real notes.
