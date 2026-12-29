#!/bin/bash
# Puts Rattle, at the commit that Scry is tested with, into .rattle/.
# Usage: ./setup.sh [path/to/a/built/rattle]
# Without a path, a compiler that publish-rattle.sh attached to a release here is downloaded, if
# rattle.sha256 names one for this commit, and kept only if its SHA-256 matches.
set -euo pipefail
prebuilt=${1:+$(realpath -- "$1")}   # before the cd, so a relative path still means what was typed
cd "$(dirname "$0")"
commit=3237c1496bb7566637d2bacf51c67d8c984d4e56
if [ ! -d .rattle/.git ]; then
  git init -q .rattle
  git -C .rattle remote add origin https://github.com/anthropics/rattle.git
fi
git -C .rattle fetch -q --depth 1 origin "$commit"
git -C .rattle checkout -q "$commit"
git -C .rattle diff --quiet HEAD || echo "warning: .rattle has local edits" >&2
compiler=.rattle/rattle/build/rattle
if [ -n "$prebuilt" ]; then
  install -D -m755 "$prebuilt" "$compiler"
fi
asset=rattle-${commit:0:12}-x86_64-linux
want=$(while read -r hash file; do if [ "$file" = "$asset" ]; then echo "$hash"; fi; done <rattle.sha256) || true
if [ ! -x "$compiler" ] && [[ $want =~ ^[0-9a-f]{64}$ ]]; then
  url=https://github.com/cdmx-in/scry/releases/download/rattle-${commit:0:12}/$asset
  new=$(mktemp)
  trap 'rm -f -- "$new"' EXIT
  curl -fsSL --connect-timeout 20 --max-time 600 "$url" >"$new" || { echo "download failed: $url" >&2; exit 1; }
  echo "$want  $new" | sha256sum -c --status ||
    { echo "the download does not match rattle.sha256, so it was not kept: $url" >&2; exit 1; }
  install -D -m755 "$new" "$compiler"
fi
[ -x "$compiler" ] || cat <<'NEXT'
No compiler yet. Building it takes 4 to 6 hours and needs rustup and 32 GiB of memory:
  (cd .rattle/antt && rustup target add x86_64-unknown-linux-musl)
  (cd .rattle/rattle && ./bootstrap.sh)
NEXT
