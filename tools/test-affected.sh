#!/usr/bin/env bash
# test-affected.sh: checks tools/affected.sh against a scratch workspace of three crates (a <- b, and c alone).
# Run: tools/test-affected.sh. Exit 0 when every case holds.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fails=0
git_() { git -C "$tmp/ws" -c user.email=t@t -c user.name=t "$@"; }
check() {  # <name> <want>: affected.sh's output in the scratch workspace
  local got; got="$(cd "$tmp/ws" && "$here/affected.sh")"
  if [[ "$got" == "$2" ]]; then echo "ok   $1: $got"; else echo "FAIL $1: wanted '$2', got '$got'"; fails=$((fails + 1)); fi
}
setbase() { mkdir -p "$tmp/ws/.superpowers/gate"; printf '%s\n%s\n' "$base" "$(git_ rev-parse "$base^{tree}")" > "$tmp/ws/.superpowers/gate/last-pass-sha"; }
# stamp: write last-pass-sha the way gate.sh does (HEAD, then the working-tree snapshot)
stamp() { mkdir -p "$tmp/ws/.superpowers/gate"; printf '%s\n%s\n' "$(git_ rev-parse HEAD)" "$(cd "$tmp/ws" && "$here/gate-snapshot.sh")" > "$tmp/ws/.superpowers/gate/last-pass-sha"; }
reset() { git_ checkout -q master 2>/dev/null; git_ branch -q -D work 2>/dev/null; git_ reset -q --hard "$base"; git_ clean -qfd; rm -rf "$tmp/ws/.superpowers"; setbase; }

mkdir -p "$tmp/ws" && cd "$tmp/ws" || exit 1
git init -q -b master .
printf '[workspace]\nmembers = ["a", "b", "c"]\nresolver = "2"\n' > Cargo.toml
for n in a b c; do
  mkdir -p $n/src; printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2021"\n' $n > $n/Cargo.toml
  echo "pub fn f() {}" > $n/src/lib.rs
done
printf '[dependencies]\na = { path = "../a" }\n' >> b/Cargo.toml
mkdir docs; echo x > docs/x.md; printf 'target/\n.superpowers/\n' > .gitignore
cargo generate-lockfile --offline -q 2>/dev/null
git_ add -A; git_ commit -qm base; base="$(git_ rev-parse HEAD)"; setbase

echo "// e" >> a/src/lib.rs;            check "edit in a (dependent b follows)" "-p a -p b"; reset
echo "// e" >> c/src/lib.rs;            check "edit in c" "-p c"; reset
echo "// e" >> b/src/lib.rs;            check "edit in b (a unaffected)" "-p b"; reset
git_ checkout -q -b work; echo "// e" >> a/src/lib.rs; git_ commit -qam e
                                        check "committed edit in a" "-p a -p b"; reset
echo "// e" >> a/src/lib.rs; git_ add -A; check "staged edit in a" "-p a -p b"; reset
echo "pub fn g() {}" > a/src/new.rs;    check "untracked new file in a" "-p a -p b"; reset
# dev-dependency edge: c gets a dev-dependency on a, so an edit in a reaches c as well (the Cargo.toml change is
# committed into the base, so only the edit in a counts)
printf '[dev-dependencies]\na = { path = "../a" }\n' >> c/Cargo.toml; git_ commit -qam dev; base="$(git_ rev-parse HEAD)"; setbase
echo "// e" >> a/src/lib.rs;            check "dev-dependency edge counts" "-p a -p b -p c"; reset
echo "# e" >> Cargo.toml;               check "root Cargo.toml" "--workspace"; reset
echo "# e" >> Cargo.lock;               check "Cargo.lock" "--workspace"; reset
mkdir -p tools; echo x > tools/gate.sh; check "tools/ file" "--workspace"; reset
echo y >> docs/x.md;                    check "docs-only edit" "none"; reset
rm -rf .superpowers;                    check "no last-pass-sha: no base" "--workspace"; setbase
mkdir -p .cargo .config; echo x > .cargo/config.toml;   check ".cargo/ file" "--workspace"; reset
echo x > rust-toolchain.toml;           check "rust-toolchain.toml" "--workspace"; reset
mkdir -p .config; echo x > .config/nextest.toml; check ".config/nextest.toml" "--workspace"; reset
mkdir -p c/tests/data; echo x > c/tests/data/f.txt; check "test data under c/tests belongs to c" "-p c"; reset
echo y > stray.txt;                     check "file outside every member" "--workspace"; reset
# last-pass-sha: a fix round retests only what the fix touched
git_ checkout -q -b work
echo "// e" >> a/src/lib.rs; git_ commit -qam e1; stamp
echo "// e" >> c/src/lib.rs;            check "since last-pass-sha only c" "-p c"
git_ checkout -q -- c/src/lib.rs
                                        check "no change since last-pass-sha" "none"
echo "// e" >> c/src/lib.rs
echo 0000000000000000000000000000000000000000 > .superpowers/gate/last-pass-sha
                                        check "unknown last-pass-sha" "--workspace"
git_ checkout -q -- c/src/lib.rs; stamp; head -n1 .superpowers/gate/last-pass-sha > "$tmp/l1"; cp "$tmp/l1" .superpowers/gate/last-pass-sha
                                        check "missing tree line" "--workspace"
printf '%s\ngarbage\n' "$(git_ rev-parse HEAD)" > .superpowers/gate/last-pass-sha
                                        check "garbled tree line" "--workspace"
echo "// e" >> c/src/lib.rs
git_ checkout -q -b side "$base"; echo "// s" >> c/src/lib.rs; git_ commit -qam s; side="$(git_ rev-parse HEAD)"
git_ checkout -q work; echo "$side" > .superpowers/gate/last-pass-sha
                                        check "last-pass-sha not an ancestor" "--workspace"
rm -rf .superpowers
# a dirty edit in c passed the gate beside a committed edit in a; then the dirty edit is discarded: the stored tree
# had it, HEAD does not, so c is in the diff and the scope is never none
git_ checkout -q master; git_ reset -q --hard "$base"; git_ clean -qfd
echo "// e" >> a/src/lib.rs; git_ commit -qam ea; echo "// e" >> c/src/lib.rs; stamp
git_ checkout -q -- c/src/lib.rs
                                        check "discarded tested dirty edit is not skipped" "-p c"
# HEAD moved with an identical tree (commit the dirty edit, then no change)
echo "// e" >> c/src/lib.rs; stamp; git_ commit -qam ec
                                        check "only HEAD moved, tree identical" "none"
rm -rf .superpowers
# a failing git call: a fake git that always fails
mkdir "$tmp/fakegit"; printf '#!/bin/sh\nexit 1\n' > "$tmp/fakegit/git"; chmod +x "$tmp/fakegit/git"
git_ reset -q --hard "$base"; setbase; echo "// e" >> c/src/lib.rs
got="$(cd "$tmp/ws" && PATH="$tmp/fakegit:$PATH" "$here/affected.sh")"
if [[ "$got" == "--workspace" ]]; then echo "ok   failing git: $got"; else echo "FAIL failing git: got '$got'"; fails=$((fails + 1)); fi
# a failing cargo metadata call: a fake cargo that always fails
git_ checkout -q master; git_ reset -q --hard "$base"; git_ clean -qfd; setbase
mkdir "$tmp/fakebin"; printf '#!/bin/sh\nexit 1\n' > "$tmp/fakebin/cargo"; chmod +x "$tmp/fakebin/cargo"
echo "// e" >> c/src/lib.rs
got="$(cd "$tmp/ws" && PATH="$tmp/fakebin:$PATH" "$here/affected.sh")"
if [[ "$got" == "--workspace" ]]; then echo "ok   failing cargo metadata: $got"; else echo "FAIL failing cargo metadata: got '$got'"; fails=$((fails + 1)); fi
# a changed file outside every member, in a subfolder
echo y > stray.txt;                     check "file outside every member" "--workspace"; rm stray.txt
(( fails == 0 )) && echo "all cases ok" || { echo "$fails case(s) failed"; exit 1; }
