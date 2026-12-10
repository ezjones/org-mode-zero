# Task 3 note: warnings denied by workspace lints

What changed: `-D warnings` used to come from a `RUSTFLAGS` export in `tools/gate.sh` (and `tools/run-windows.sh`).
RUSTFLAGS is part of cargo's build fingerprint for every crate, so a gate build and a plain `cargo build` rebuilt every
dependency against each other. Now `[workspace.lints.rust] warnings = "deny"` in the root `Cargo.toml` plus
`[lints] workspace = true` in all ten crates passes the lint level as a per-crate flag on workspace crates only;
dependencies are built with `--cap-lints allow` and the fingerprint of a dependency no longer differs.

Verified (proof log: `.superpowers/loop/20261124-092121/step-3/proof.log`):
- With `RUSTFLAGS` unset, an unused variable in `org-core` fails `cargo build -p org-core` ("-D unused-variables
  implied by -D warnings"); reverted.
- After a workspace build, `cargo test -p org-core --no-run` compiles only `org-core` (no dependency crates).
- `cargo doc -p org-core --no-deps`: cargo also passes the workspace lint table to rustdoc, so a broken intra-doc link
  fails the doc build (`error: unresolved link`). So rustdoc lints stay denied; nothing was lost there.

Not covered by `warnings = "deny"` that `-D warnings` covered: only warnings emitted outside a workspace crate's own
lint pass. Concretely, `RUSTFLAGS` also hit build scripts and proc-macros (host crates) and warnings in dependencies
when `--cap-lints` did not apply (it always does for registry deps, so none). Cargo's own warnings (for example
unused manifest keys) were never covered by either. Compiler warnings that are not lints (a few `rustc` diagnostics
such as future-incompat notes) were covered by `-D warnings` and are not by the lint table; none exist today (the
workspace builds clean). It does not matter for the gate's purpose. If clippy is added later, `cargo clippy` honours
the same `[lints.rust]` table, but `clippy::` lints need their own `[workspace.lints.clippy]` entry.
