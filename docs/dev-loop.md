# Dev loop: which command, when

Use the cheapest layer that answers your question. Seconds below are warm-cache figures from
`docs/superpowers/reviews/build-speed/2026-11-24-after.md`; they are indicative only (other cargo processes and load
were present during the runs).

| layer | command | warm time |
|---|---|---|
| check | `cargo check -p <crate>` | not measured (a few seconds expected) |
| test one crate / one test | `cargo nextest run -p <crate> --profile task -E 'test(<name>)'` | build 6-21 s, tests about 15 s for en-app / org-core |
| gate, quick | `tools/gate.sh` | org-core one-line change: build 8-21 s + test about 15 s (was 274-302 s + 39-47 s) |
| gate, full | `tools/gate.sh --full` (last task of a plan: adds perf, corpus, windows-build) | minutes; whole workspace |
| Windows build | `tools/run-windows.sh --build` | 241 s in the after run, see below |

While editing, use the first two layers. Run the gate once, when the change is done (in a loop, the coordinator runs
it, not the implementer).

## Manual builds

Put the shim first on `PATH` so a by-hand `cargo` uses the shared target folder (`~/.cache/emacsnext/target`) and never
builds another worktree's code:

    PATH=$PWD/tools/cargo-shim:$PATH cargo check -p org-core

Warnings are denied by the workspace lints, not `RUSTFLAGS`, so gate and hand builds share dependency output.

## Scoping

The quick gate builds and tests only the packages `tools/affected.sh` prints: changed packages plus their dependents
(dev-dependencies included). It prints `gate: scope: ...`. Any doubt (no or unknown base, root `Cargo.toml` /
`Cargo.lock`, `tools/`, `.cargo/`, toolchain or nextest config, a failing git or `cargo metadata` call) means
`--workspace`; docs-only means `none`. `--full` always runs everything.

## Toolchain pin

`rust-toolchain.toml` pins the channel (1.99.1). The gate's first stage `toolchain` fails when `rustc -V` differs
(`--full` also checks the Windows `cargo.exe`). Fix with `dnf versionlock` on Linux or rustup on Windows. Fedora's
rustc ignores the file; Windows rustup honours it.

## Windows build was slower in the after run

S7 took 241 s and compiled 423 dependency crates, against 82.6 s and 10 at baseline. Likely cause: the Windows target
folder was invalidated by this branch (workspace lints replacing `RUSTFLAGS="-D warnings"`, and the pinned toolchain),
so it was a one-time rebuild. A second build was measured afterwards: 6.9 s, 1 crate compiled (confirmed).
