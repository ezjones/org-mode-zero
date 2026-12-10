# Build speed measurements

| scenario | run | wall s | dependency crates compiled | workspace crates compiled | load (1/5/15) | cargo processes seen |
|---|---|---|---|---|---|---|
| S5 | build-en-app | 34.4 | 0 | 2 | 20.90 38.72 38.20 | none |
| S5 | test-org-core | 0.2 | 0 | 0 | 13.49 34.88 36.93 | 875743 /usr/bin/env bash ~/gitrepos/ezwrite/tools/cargo-shim/cargo test --no-run -p ezw-core -v| |

