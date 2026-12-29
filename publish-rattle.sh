#!/bin/bash
# Attaches the Rattle compiler that was built in .rattle/ to a release here, and pins it in
# rattle.sha256, so that ./setup.sh can fetch it and nobody has to build it again.
# Usage: ./publish-rattle.sh, on the machine that built it. Needs gh, signed in with the right to
# release. Commit rattle.sha256 afterwards.
set -euo pipefail
cd "$(dirname "$0")"
die() { echo "publish-rattle: $*" >&2; exit 1; }
want=$(sed -n 's/^commit=//p' setup.sh)
commit=$(git -C .rattle rev-parse HEAD 2>/dev/null) || die "there is no .rattle: run ./setup.sh first"
[ "$commit" = "$want" ] || die ".rattle is at $commit, and setup.sh wants $want"
git -C .rattle diff --quiet HEAD || die ".rattle has local edits, so its compiler is not that of $want"
compiler=.rattle/rattle/build/rattle
[ -x "$compiler" ] || die "there is no built compiler at $compiler"

tag=rattle-${commit:0:12}
asset=$tag-x86_64-linux
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$compiler" "$work/$asset"
# Rattle is under Apache 2.0, which wants both of these to go with a copy.
cp .rattle/LICENSE .rattle/NOTICE "$work"
(cd "$work" && sha256sum "$asset") >"$work/sum"
# Not the latest release: the download links in the README must keep pointing at Scry itself.
gh release create "$tag" --repo cdmx-in/scry --prerelease --latest=false \
  --title "Rattle compiler at ${commit:0:12}" \
  --notes "The Rattle compiler, built from https://github.com/anthropics/rattle at $commit for x86_64 Linux. ./setup.sh downloads it and checks it against rattle.sha256. It is not Scry: that is under Releases, without \"rattle\" in the name." \
  "$work/$asset" "$work/LICENSE" "$work/NOTICE"
cp "$work/sum" rattle.sha256
echo "Attached $asset to the release $tag. Now commit rattle.sha256."
