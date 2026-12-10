#!/usr/bin/env bash
# affected.sh: the cargo package arguments for what this worktree's change can affect, for the gate's quick tier.
#   prints  -p a -p b   the changed workspace packages plus every workspace package that depends on them
#                       (dev-dependencies included, so a dependent's tests run too)
#           --workspace any doubt (see below)
#           none        only docs changed: nothing to build or test
# Base: .superpowers/gate/last-pass-sha, written by gate.sh: line 1 the HEAD, line 2 the working-tree snapshot tree
# (tools/gate-snapshot.sh) the gate passed on. Changed files = the diff between that tree and the current snapshot.
# Doubt, so --workspace: no or unknown base (no last-pass-sha, no or unknown tree line), a base that is not an ancestor of HEAD, a changed file outside every
# member that is not docs, a root Cargo.toml / Cargo.lock, .cargo/, rust-toolchain*, .config/, vendor/, tools/, CI
# files, or any failing git, jq or cargo metadata call. Granularity is the crate. Needs bash, git, jq, cargo.
set -uo pipefail

main() {
  local top sha tree cur meta files
  top="$(git rev-parse --show-toplevel)" || return 1
  top="$(cd "$top" && pwd -P)"; cd "$top" || return 1
  command -v jq >/dev/null || return 1

  # No last-pass-sha: no base, so doubt.
  [[ -s .superpowers/gate/last-pass-sha ]] || return 1
  sha="$(head -n1 .superpowers/gate/last-pass-sha)"
  git cat-file -e "$sha^{commit}" 2>/dev/null || return 1
  git merge-base --is-ancestor "$sha" HEAD || return 1
  tree="$(sed -n 2p .superpowers/gate/last-pass-sha)"
  [[ "$tree" =~ ^[0-9a-f]{40,64}$ ]] || return 1
  [[ "$(git cat-file -t "$tree" 2>/dev/null)" == tree ]] || return 1
  cur="$("$(dirname "$0")/gate-snapshot.sh")" || return 1
  [[ "$cur" =~ ^[0-9a-f]{40,64}$ ]] || return 1

  # --no-renames: a moved file lists both its old and new path. Untracked files are in the snapshot, ignored ones are not.
  files="$(git diff-tree --name-only -r --no-renames "$tree" "$cur" | sort -u; exit "${PIPESTATUS[0]}")" || return 1
  if [[ -z "$files" ]]; then echo none; return 0; fi

  meta="$(cargo metadata --format-version 1 --no-deps --offline 2>/dev/null)" || meta="$(cargo metadata --format-version 1 --no-deps 2>/dev/null)" || return 1

  local pkgs=""
  pkgs="$(jq -r --rawfile files <(printf '%s\n' "$files") --arg top "$top" '
    def dir: sub("/[^/]*$"; "");
    . as $m
    | [ .packages[] | select(.id as $i | $m.workspace_members | index($i)) ] as $ws
    | ($ws | map({name, dir: (.manifest_path | dir), deps: [.dependencies[] | select(.path != null) | .path]})) as $p
    | ($files | split("\n") | map(select(. != ""))) as $all
    # not docs, and what makes every package doubtful
    | ($all | map(select((test("^[^/]*\\.md$") or startswith("docs/")) | not))) as $code
    | if ($code | length) == 0 then "none"
      elif ($code | any(. == "Cargo.toml" or . == "Cargo.lock" or startswith(".cargo/") or startswith("rust-toolchain")
                        or startswith(".config/") or startswith("vendor/") or startswith("tools/")
                        or startswith(".github/") or startswith(".gitlab") or startswith(".circleci/")
                        or . == "Jenkinsfile" or . == ".travis.yml" or . == "azure-pipelines.yml")) then "--workspace"
      else
        ($code | map(. as $f | ($top + "/" + $f) as $abs
              | [ $p[] | select(.dir as $d | $abs | startswith($d + "/")) ]
              | if length == 0 then null else (max_by(.dir | length) | .name) end)) as $own
        | if ($own | any(. == null)) then "--workspace"
          else
            ($own | unique) as $start
            | ($p | map({(.dir): .name}) | add) as $byDir
            | ( {set: $start}
                | until(
                    ( . as $s | [ $p[] | select(.name as $n | ($s.set | index($n)) | not)
                                  | select(.deps | any(. as $d | $byDir[$d] as $dn | $dn != null and ($s.set | index($dn))))
                                  | .name ] ) | length == 0;
                    . as $s | .set = ($s.set + [ $p[] | select(.name as $n | ($s.set | index($n)) | not)
                                  | select(.deps | any(. as $d | $byDir[$d] as $dn | $dn != null and ($s.set | index($dn))))
                                  | .name ] | unique))
                | .set | map("-p " + .) | join(" ") )
          end
      end' <<<"$meta")" || return 1
  [[ -n "$pkgs" ]] || return 1
  echo "$pkgs"
}

out="$(main 2>/dev/null)" && [[ -n "$out" ]] && echo "$out" || echo --workspace
