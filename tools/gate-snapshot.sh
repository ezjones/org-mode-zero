#!/usr/bin/env bash
# gate-snapshot.sh: prints the tree object of the working tree (HEAD plus staged, unstaged and untracked files, .gitignore
# honoured), made in a temporary index so the real index is untouched. Exit 1 on any failure. Used by gate.sh and affected.sh.
set -uo pipefail
cd "$(git rev-parse --show-toplevel)" || exit 1
idx="$(mktemp)" || exit 1; trap 'rm -f "$idx"' EXIT
export GIT_INDEX_FILE="$idx"
git read-tree HEAD >/dev/null && git add -A >/dev/null && git write-tree
