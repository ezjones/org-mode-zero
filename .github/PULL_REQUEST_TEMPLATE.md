## Summary

<!-- Briefly describe what this pull request changes and why. -->

## Related issue(s)

<!-- e.g. Fixes #123 (if applicable) -->

## Testing

<!-- Describe the tests added or updated and how you verified the change. -->

## Checklist

- [ ] `tools/gate.sh` passes locally (and `tools/gate.sh --full` if required for the change).
- [ ] Zero compiler warnings (`warnings = "deny"`).
- [ ] If adding or changing commands/keybindings: updated `crates/en-ext/src/lib.rs` for all three key presets (`emacs`, `windows`, `macos`) and verified conflict/shadowing tests pass.
- [ ] If adding integration tests: added as a module in `crates/<crate>/tests/it/` (not a new top-level `tests/*.rs`).
- [ ] Preserves core invariants: lossless `Splice` editing, single write door (`org_store::save` / `move_file` / `write_export`), and GPL-3.0-compatible dependencies only.
- [ ] Privacy check: all fixtures, tests, docs, and examples use synthetic data only (no real note names, headings, local paths, usernames, or machine names).
