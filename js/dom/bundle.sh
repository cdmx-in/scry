#!/bin/bash
# Packs shim.js, linkedom and parse5, at the versions in package-lock.json, into bundle.js, which is what the
# engine runs. Run it after a change here, and commit the bundle. Usage: js/dom/bundle.sh [--check]
# --check changes nothing, and fails if the committed bundle is not what this makes. Needs Node and npm.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
npm ci --prefix "$here" --ignore-scripts --no-audit --no-fund --silent
made=$(mktemp)
trap 'rm -f "$made"' EXIT
"$here/node_modules/.bin/esbuild" "$here/shim.js" --bundle --format=iife --target=es2023 --platform=browser \
  --alias:htmlparser2="$here/parser.js" --alias:htmlparser2-itself="$here/node_modules/htmlparser2" \
  --banner:js='// Made by bundle.sh. What is in it, and under which licences: THIRD-PARTY.md.' \
  --minify --legal-comments=none --log-level=warning > "$made"
if [ "${1:-}" = --check ]; then
  cmp "$made" "$here/bundle.js" && echo "bundle.js is what its sources make"
else
  cat "$made" > "$here/bundle.js"
fi
