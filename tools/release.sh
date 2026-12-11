#!/usr/bin/env bash
# Build, pack and publish a release.
#   tools/release.sh <version> [--prerelease] [--dry-run]
#
# Needs: a clean main equal to origin/main, a passing gate at HEAD (.superpowers/gate/last-pass-sha),
# docs/releases/v<version>.md, and en-app's Cargo version equal to <version>.
# Builds Linux (stripped) and Windows (tools/run-windows.sh --build, no .pdb), packs each with
# crates/en-app/licenses/ and a generated THIRD-PARTY-LICENSES.txt, writes SHA256SUMS, tags v<version>
# here and publishes the archives to the public releases repo ($RELEASE_REPO). --dry-run stops after packing.
set -euo pipefail

die() { echo "release: $*" >&2; exit 1; }

v="${1:-}"; [[ $v =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: tools/release.sh <x.y.z> [--prerelease] [--dry-run]"
shift
pre=(); dry=0
for a in "$@"; do
  case $a in --prerelease) pre=(--prerelease) ;; --dry-run) dry=1 ;; *) die "unknown argument $a" ;; esac
done

PUBLIC="${RELEASE_REPO:-ezjones/org-mode-zero}"
NAME=orgzero
tag="v$v"
root=$(git rev-parse --show-toplevel); cd "$root"
notes="docs/releases/$tag.md"

[[ $(git branch --show-current) == main ]] || die "not on main"
[[ -z $(git status --porcelain) ]] || die "the working tree is not clean"
git fetch -q origin
[[ $(git rev-parse HEAD) == $(git rev-parse origin/main) ]] || die "main differs from origin/main"
[[ -f $notes ]] || die "write $notes first"
[[ $(head -1 .superpowers/gate/last-pass-sha 2>/dev/null) == $(git rev-parse HEAD) ]] || die "no passing gate at HEAD: run tools/gate.sh"
cv=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/en-app/Cargo.toml | head -1)
[[ $cv == "$v" ]] || die "crates/en-app/Cargo.toml says $cv, not $v"
git rev-parse -q --verify "refs/tags/$tag" >/dev/null && die "tag $tag already exists"

dist="${CARGO_TARGET_DIR:-$HOME/.cache/emacsnext/target}/dist/$tag"
rm -rf "$dist"; mkdir -p "$dist"

# No personal paths in what ships: rustc writes the build machine's paths (cargo registry, target folder) into panic
# messages and line tables. Both builds remap the home folder (Windows: tools/run-windows.sh), and the packed
# binaries are checked below.
echo "==> Linux build"
RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--remap-path-prefix=$HOME=/build" \
  PATH="$root/tools/cargo-shim:$PATH" cargo build --release -p en-app -p en-cli
ltgt="${CARGO_TARGET_DIR:-$HOME/.cache/emacsnext/target}/release"

echo "==> Windows build"
tools/run-windows.sh --build
winuser="${EN_WINUSER:-$(powershell.exe -NoProfile -Command '$env:USERNAME' 2>/dev/null | tr -d '\r\n' || true)}"
wtgt="/mnt/c/Users/${winuser:-$USER}/emacsnext-target/x86_64-pc-windows-msvc/release"

echo "==> third-party licences"
PATH="$root/tools/cargo-shim:$PATH" cargo metadata --format-version 1 \
  | jq -r '.packages[] | select(.source != null) | "\(.name) \(.version): \(.license // "see \(.license_file)") \(.repository // "")"' \
  | sort -u > "$dist/third-party.txt"
{
  echo "Org Mode Zero $v bundles the Rust crates below, each under the licence named."
  echo "MPL-2.0 crates are unmodified; their source is at the repository listed."
  echo "Fonts, Typst, doom-themes and Lucide licences are in licenses/."
  echo
  cat "$dist/third-party.txt"
} > "$dist/THIRD-PARTY-LICENSES.txt"

pack() { # pack <dir name> <app src> <cli src> <app name> <cli name>
  local d="$dist/$1"
  mkdir -p "$d/licenses"
  cp "$2" "$d/$4"; cp "$3" "$d/$5"
  cp crates/en-app/licenses/* "$d/licenses/"
  cp "$dist/THIRD-PARTY-LICENSES.txt" "$d/"
}

pack "$NAME-$v-linux-x64" "$ltgt/orgzero" "$ltgt/orgzero-cli" "$NAME" "$NAME-cli"
strip "$dist/$NAME-$v-linux-x64/$NAME" "$dist/$NAME-$v-linux-x64/$NAME-cli"
tar -C "$dist" -czf "$dist/$NAME-$v-linux-x64.tar.gz" "$NAME-$v-linux-x64"

pack "$NAME-$v-windows-x64" "$wtgt/orgzero.exe" "$wtgt/orgzero-cli.exe" "$NAME.exe" "$NAME-cli.exe"
(cd "$dist" && zip -qr "$NAME-$v-windows-x64.zip" "$NAME-$v-windows-x64")

echo "==> no personal paths in the binaries"
for f in "$dist/$NAME-$v-linux-x64/$NAME" "$dist/$NAME-$v-linux-x64/$NAME-cli" \
         "$dist/$NAME-$v-windows-x64/$NAME.exe" "$dist/$NAME-$v-windows-x64/$NAME-cli.exe"; do
  for needle in "$HOME/" "/home/$USER/" "Users\\${winuser:-$USER}\\" "Users/${winuser:-$USER}/"; do
    if grep -a -q -i -F -e "$needle" "$f"; then die "$(basename "$f") names a build-machine path ($needle...)"; fi
  done
done

(cd "$dist" && sha256sum "$NAME-$v-linux-x64.tar.gz" "$NAME-$v-windows-x64.zip" > SHA256SUMS)
glibc=$(objdump -T "$dist/$NAME-$v-linux-x64/$NAME" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)
echo "==> packed in $dist (Linux needs $glibc)"
ls -la "$dist"/*.tar.gz "$dist"/*.zip "$dist/SHA256SUMS"
(( dry )) && { echo "release: dry run, nothing tagged or published"; exit 0; }

git tag -a "$tag" -m "Org Mode Zero $v"
git push -q origin "$tag"
extra=()
tour="${EN_TOUR_MP4:-$root/.superpowers/media/orgzero-tour.mp4}"
if [[ -f $tour ]]; then extra=("$tour"); else echo "release: no $tour, publishing without the tour video"; fi
gh release create "$tag" -R "$PUBLIC" "${pre[@]}" --title "Org Mode Zero $v" --notes-file "$notes" \
  "$dist/$NAME-$v-linux-x64.tar.gz" "$dist/$NAME-$v-windows-x64.zip" "$dist/SHA256SUMS" "${extra[@]}"
echo "release: published $tag to $PUBLIC"
