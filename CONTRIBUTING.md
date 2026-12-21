# Contributing to Org Mode Zero

Thank you for your interest in contributing to **Org Mode Zero**. Contributions — bug reports,
documentation improvements, tests, and code changes — are welcome.

Org Mode Zero is licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`).
By submitting a pull request, you agree that your contributions will be licensed under the same terms.

---

## Building from source

### Prerequisites

- **Rust toolchain:** Pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (`1.99.1`, with `clippy`
  and `rustfmt`). Installing [rustup](https://rustup.rs) will pick it up automatically.
- **Test runner:** [`cargo-nextest`](https://nexte.st/) is used by the repository gate to run tests:
  ```sh
  cargo install cargo-nextest --locked
  ```
- **Linux GPUI system libraries** (Debian/Ubuntu):
  ```sh
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends \
    build-essential pkg-config cmake clang \
    libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libfreetype-dev libfontconfig1-dev libwayland-dev libvulkan-dev
  ```

### Building and running

The repository provides [`tools/cargo-shim`](tools/cargo-shim/cargo) so builds share a single target
directory across worktrees safely without rebuilding dependencies:

```sh
PATH="$PWD/tools/cargo-shim:$PATH" cargo build --workspace --all-targets
```

To run the desktop app against a scratch folder of `.org` files:

```sh
PATH="$PWD/tools/cargo-shim:$PATH" cargo run --release -p en-app -- --root ~/scratch-org
```

Notes:
- On Linux (especially WSLg), headless GPUI tests and runs export `WAYLAND_DISPLAY=` (the gate does
  this automatically).
- On WSL targeting Windows, use `tools/run-windows.sh --build`.
- Plain `cargo build --release -p en-app` with the pinned toolchain also works outside worktrees.

---

## Running the verification gate

Every change must pass [`tools/gate.sh`](tools/gate.sh) before landing:

```sh
tools/gate.sh          # quick tier (run for every task / PR)
tools/gate.sh --full   # full tier (adds Windows toolchain/build, perf budgets, and corpus check)
```

Stage logs are written under `.superpowers/gate/<timestamp>/`.

### What `tools/gate.sh` checks

1. **`toolchain`** — Verifies `rustc` matches the channel pinned in `rust-toolchain.toml`.
2. **`cargo-build`** — Compiles affected workspace crates (determined by `tools/affected.sh`, or the
   full `--workspace` when root config/tooling changes) with `--all-targets`.
3. **`cargo-test`** — Runs unit and integration tests via `cargo nextest run --profile task` and runs
   doctests via `cargo test --doc`.
4. **`fs-write-grep`** — Fails if any filesystem-writing call (`fs::write`, `File::create`,
   `OpenOptions`, `fs::rename`, `create_dir_all`, `remove_file`, `set_permissions`, etc.) appears
   outside the four approved writer modules (`crates/org-index/src/cache.rs`,
   `crates/en-app/src/app_data.rs`, `crates/org-store/src/atomic.rs`,
   `crates/org-store/src/rename.rs`) unless explicitly annotated `// gate: allowed` in tempdir test code.
5. **`export-door`** — Verifies `write_export(` and `write_new(` are only called through the export
   and atomic store doors, and that `crates/org-export` performs no filesystem, network, or process
   operations and adds no HTTP-fetching dependencies.
6. **`motion-tokens-grep`** — Ensures every motion duration, spring, and bezier literal in
   `crates/en-app/src` lives in `crates/en-app/src/motion/tokens.rs` (non-motion timers must be marked
   `// gate: allowed`).

When running a single crate's tests manually:

```sh
WAYLAND_DISPLAY= PATH="$PWD/tools/cargo-shim:$PATH" cargo nextest run -p <crate> --profile task
```

---

## Core architectural invariants

Read [`CLAUDE.md`](CLAUDE.md) for the complete, binding rules across all subsystems. Every
contributor must respect these core invariants:

- **Lossless `Splice` editing:** The source text is the single source of truth. Never re-emit `.org`
  text from a parsed tree. Edit operations return byte `Splice`s over `&str` so untouched bytes,
  line endings (`LF` / `CRLF`), and UTF-8 BOMs stay intact. Heading levels use `usize` with no depth
  cap.
- **Single write door (`org_store::save`):** User files reach disk only through `org_store::save` /
  `save_pair` (`crates/org-store/src/atomic.rs`), are renamed only through `org_store::move_file`
  (`crates/org-store/src/rename.rs`), and exported files are written only through
  `org_store::write_export` (`crates/org-store/src/export.rs`). App data and the index cache live only
  in `crates/en-app/src/app_data.rs` and `crates/org-index/src/cache.rs`. Never write to `~/org` or
  a real notes folder (`EMACSNEXT_WRITE_GUARD=1` enforces this at runtime in tests).
- **Single command and key registry:** All command IDs, `M-x` names, descriptions, menu entries, and
  key bindings live exclusively in [`crates/en-ext/src/lib.rs`](crates/en-ext/src/lib.rs). Any new
  command must be wired for all three key presets (`emacs`, `windows`, `macos`) and pass conflict,
  shadowing, and prefix-clash tests. Commands always dispatch through `Workspace::run_command`.
- **Single integration test binary per crate:** Add new integration tests as modules under
  `crates/<crate>/tests/it/<name>.rs` with a `mod <name>;` declaration in `tests/it/main.rs`. Do not
  create new top-level `tests/*.rs` files (each one would re-link GPUI into a separate binary).
- **Zero warnings:** `[workspace.lints.rust] warnings = "deny"` is enabled workspace-wide. Fix all
  compiler warnings rather than suppressing them unnecessarily.
- **GPL-3.0-compatible dependencies only:** Every new crate dependency or bundled asset must carry a
  licence compatible with `GPL-3.0-or-later`. `org-core` must keep zero normal dependencies.
- **Privacy and synthetic test data:** Never commit real note names, personal headings, local file
  paths, usernames, or machine names in code, tests, docs, screenshots, or issue reports. All test
  corpora and fixtures must be synthetic.

---

## Submitting a pull request

1. Keep pull requests focused on one change or fix.
2. Add tests covering your change (headless UI tests use `#[gpui_kit::test]` and assert on text,
   offsets, rows, file bytes, or state — never font metrics).
3. Run `tools/gate.sh` and confirm all stages pass cleanly.
4. Fill out the pull request checklist when opening your PR.
