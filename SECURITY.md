# Security Policy

## Supported versions

Org Mode Zero is currently in pre-release. Security fixes are applied to `main` and shipped in the
next pre-release build.

| Version | Supported |
|---|---|
| Latest pre-release on `main` (currently `v0.1.5`) | Yes |
| Older pre-releases (`< v0.1.5`) | No |

---

## Reporting a vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately through **GitHub Security Advisories** for this repository:

- [Report a vulnerability on `ezjones/org-mode-zero`](https://github.com/ezjones/org-mode-zero/security/advisories/new)

When submitting a report, please include:

- A clear description of the vulnerability and its potential impact.
- Minimal reproduction steps using **synthetic** `.org` input (please do not attach personal notes).
- The Org Mode Zero version (or commit hash) and operating system.
- Any suggested fix or mitigation, if you have one.

We will acknowledge reports as soon as possible and coordinate a fix and disclosure timeline with you.

---

## Security design guarantees

Org Mode Zero is built around strict boundaries to keep your plain `.org` files and system safe when
opening untrusted or third-party notes:

- **No code execution from `.org` files or links:**
  - `elisp:`, `shell:`, and unknown link schemes never execute anything.
  - Web links (`http:` / `https:`) are handed to the system browser as a single `argv` element, never
    passed through a shell.
  - Non-Org file links open directly only if their extension is on an explicit allow-list; other file
    links are revealed in the file manager rather than launched.
  - Source blocks (`#+BEGIN_SRC`) are styled and exported only — Org Mode Zero never executes or
    tangles Babel code blocks.
- **Isolated export pipeline (`org-export`):**
  - The `org-export` crate performs no network access, no filesystem reads or writes, and no child
    process spawning. This invariant is enforced mechanically by the `export-door` stage in
    [`tools/gate.sh`](tools/gate.sh).
  - The embedded Typst world serves only the explicit in-memory files passed to it (`main.typ`,
    `en.typ`, template assets, and validated images); external Typst packages and ambient filesystem
    reads are denied.
  - Linked images and user templates are loaded read-only off the UI thread with extension and size
    caps, and template loading refuses to follow symlinks outside the template's folder.
- **Single write door and atomic, symlink-safe saves (`org-store`):**
  - User files are written only through `org_store::save` (`crates/org-store/src/atomic.rs`) and
    renamed only through `org_store::move_file` (`crates/org-store/src/rename.rs`), enforced by the
    `fs-write-grep` stage in `tools/gate.sh`.
  - Saves write to a temporary file in the same directory, flush (`fsync`), and atomically rename
    over the canonical target — preserving symlinks and Unix file modes, cleaning up temporary files
    on failure, verifying `blake3` hashes to catch external edits, respecting Emacs `.#` lock files,
    and refusing to save lossy (non-UTF-8) buffers.
  - Exports write only through `org_store::write_export`, which refuses `.org` / `.org_archive`
    targets, the source file, non-regular files, dangling symlinks, and unconfirmed overwrites.
- **Release verification (`SHA256SUMS`):**
  - Every GitHub Release includes a `SHA256SUMS` file so you can verify downloaded archives and
    binaries before running them.
