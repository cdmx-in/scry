#!/bin/bash
# Runs a built scry against pages served on loopback.  Usage: tests/test.sh path/to/scry
set -euo pipefail
scry=$(realpath "$1")
here=$(cd "$(dirname "$0")" && pwd)
site=$(mktemp -d)
cp -r "$here/pages/." "$site"
{ echo '<title>Long</title>'; for n in $(seq 400); do echo "<p>Paragraph number $n.</p>"; done; } > "$site/long.html"
{ for n in $(seq 3000); do echo "<a href=/page/$n></a>"; done; } > "$site/many.html"
echo '<p>a file with a space</p>' > "$site/a b.html"

python3 -I -u "$here/server.py" "$site" > "$site.log" 2>&1 &
server=$!
trap 'kill $server; rm -rf "$site" "$site.log" "$site.err"' EXIT
port=
for _ in $(seq 50); do
  port=$(head -1 "$site.log")
  [ -n "$port" ] && break
  sleep 0.1
done
base=http://127.0.0.1:$port

failed=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; failed=1; }
has() { if grep -qF -- "$2" <<< "$3"; then ok "$1"; else bad "$1: no '$2'"; fi; }
hasnt() { if grep -qF -- "$2" <<< "$3"; then bad "$1: found '$2'"; else ok "$1"; fi; }
run() { timeout 60 "$scry" --allow-private "$@" 2>&1; }
# refused NAME NEEDLE ARGUMENTS...: it must fail, and say why.
refused() {
  local name=$1 needle=$2 output
  shift 2
  if output=$(timeout 60 "$scry" "$@" 2>&1); then bad "$name: it succeeded"; else has "$name" "$needle" "$output"; fi
}

page=$(run "$base/index.html")
has "status line" "200 $base/index.html" "$page"
has "page text" "Fish & chips cost < 5." "$page"
has "links are numbered" "Read the docs{1}" "$page"
has "scripts are reported" "js: not run" "$page"
hasnt "script body is dropped" "secretScript" "$page"
hasnt "style body is dropped" "color:" "$page"
hasnt "comments are dropped" "hidden comment" "$page"
has "a page cannot fake a link number" "Press (7) now" "$page"
has "a bare < stays text" "2 < 3 and 4 > 1" "$page"
mark=$(sed -n 's/^--- page text, untrusted · \([0-9a-f]\{16\}\)$/\1/p' <<< "$page")
[ -n "$mark" ] && [ "$(tail -1 <<< "$page")" = "--- end $mark" ] && ok "the text is fenced" || bad "the fence does not close"

links=$(run --links "$base/index.html")
has "--links lists whole URLs" "{1} $base/docs" "$links"
has "attributes may span lines" "{2} $base/second" "$links"
has "a URL with no path" "{2} $base/second" "$(run --links "$base")"
relative=$(run --links "$base/docs/")
has "relative links resolve" "{1} $base/index.html" "$relative"
has "sibling links resolve" "{2} $base/docs/next.html?p=1" "$relative"
has "other schemes are kept" "{3} mailto:someone@example.com" "$relative"

tricks=$(run --links "$base/tricks.html")
has "a stray quote loses nothing" "after the stray quote — & more" "$tricks"
has "href is not read from another attribute" "{1} $base/real" "$tricks"
hasnt "no link to the wrong place" "wrong.example" "$tricks"
has "spaces around =" "{2} $base/spaced" "$tricks"
has "no space before href" "{3} $base/stuck" "$tricks"
has "entities in links" "{4} $base/search?q=a&page=2" "$tricks"
has "spaces in links are escaped" "{5} $base/my%20report.pdf" "$tricks"
has "an unclosed link is numbered" "one{6}two{7}" "$tricks"
has "custom elements keep their text" "inside a custom element" "$tricks"
has "a quote in an unquoted value loses nothing" "after the odd value" "$tricks"
has "hidden characters are dropped" "visible" "$tricks"
has "lists break lines" $'Price\n5' "$tricks"

moved=$(run "$base/docs")
has "redirects are followed" "redirected to $base/docs/" "$moved"
has "only the typed URL is outside the fence" "200 $base/docs" "$(head -1 <<< "$moved")"
hasnt "the redirect target is not outside it" "$base/docs/" "$(head -1 <<< "$moved")"
has "a redirect with a space" "a file with a space" "$(run "$base/to-space")"
refused "a redirect to HTTPS says so" "needs HTTPS" --allow-private "$base/to-https"
refused "compressed pages" "compressed" --allow-private "$base/gzip"
refused "pages that are not text" "not a text page" --allow-private "$base/image"
refused "an office file is not text" "not a text page" --allow-private "$base/docx"
refused "binary without a type" "binary data" --allow-private "$base/untyped"
refused "chunked replies" "chunks" --allow-private "$base/chunked"
has "a short reply is marked" "cut short" "$(run "$base/short")"
started=$SECONDS
held=$(run "$base/held")
grep -qxF held <<< "$held" && ok "a held connection" || bad "a held connection: the body is lost"
[ $((SECONDS - started)) -lt 8 ] && ok "it stops at Content-Length" || bad "it waited for the server to close"

long=$(run "$base/long.html")
has "long pages are cut" "more characters" "$long"
[ "${#long}" -lt 4300 ] && ok "text is bounded" || bad "output is ${#long} characters"
many=$(run --links "$base/many.html")
has "the link list is cut" "more links" "$many"
[ "${#many}" -lt 9000 ] && ok "links are bounded" || bad "output is ${#many} characters"

# The reader leaves before anything is written.
code=$( { { sleep 0.3; run "$base/long.html" > /dev/fd/4; echo $? >&3; } 4>&1 | true; } 3>&1 )
[ "$code" = 0 ] && ok "a closed pipe is fine" || bad "a closed pipe gives exit $code"
code=0; "$scry" --allow-private "$base/index.html" > /dev/full 2> "$site.err" || code=$?
[ $code = 1 ] && grep -q "cannot write" "$site.err" && ok "a full disk is reported" || bad "a full disk gives exit $code"
code=0; "$scry" https://example.com/ 2> /dev/full || code=$?
[ $code = 1 ] && ok "a full error log is survived" || bad "a full error log gives exit $code"

refused "private addresses are refused" "private address" "$base/index.html"
refused "private names are refused" "private address" "http://localhost:$port/"
for host in "[::ffff:127.0.0.1]" "[::1]" "[fc00::1]" "[fe80::1]" 169.254.169.254 10.0.0.1 192.168.1.1 \
  100.64.0.1 224.0.0.1 0.0.0.0 168.63.129.16; do
  refused "refused: $host" "private address" "http://$host:$port/"
done
refused "https is refused for now" "only http://" https://example.com/
refused "header injection is refused" "control characters" $'http://example.com/\r\nX: y'
refused "an argument that is not UTF-8" "not UTF-8" $'http://\xff/'
refused "unknown options" "usage:" --link "$base/index.html"
refused "a flag after the URL" "usage:" "$base/index.html" --allow-private
refused "a URL that is too long" "too long" "http://example.com/$(printf 'a%.0s' $(seq 3000))"
has "braces in a link are escaped" "{8} $base/x%7B2%7D" "$tricks"

# A public server must not be able to send us inside. A stand-in public address needs a network
# namespace of its own, which needs root.
if unshare -n true 2> /dev/null && command -v ip > /dev/null; then
  unshare -n bash "$here/public.sh" "$scry" "$here/server.py" "$site" || failed=1
else
  echo "skip  the public-address checks need root, unshare and ip"
fi

exit $failed
