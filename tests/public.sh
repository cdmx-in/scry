#!/bin/bash
# Run by test.sh inside a network namespace of its own: gives this machine a "public" address,
# to check that neither it nor a server there gets past the address block.
# Usage: unshare -n bash public.sh path/to/scry path/to/server.py FOLDER
set -euo pipefail
scry=$1 public=93.184.216.34
ip link set lo up
ip addr add $public/24 dev lo
# A second address in the same subnet: the kernel connects to it from the first one.
ip addr add 93.184.216.35/24 dev lo
log=$(mktemp)
# server.py listens on 127.0.0.1, so run a copy that listens on every address.
python3 -I -u -c 'import sys; code = open(sys.argv[1]).read().replace("(\"127.0.0.1\", 0)", "(\"0.0.0.0\", 8000)"); sys.argv = ["server", sys.argv[2]]; exec(compile(code, "server.py", "exec"))' "$2" "$3" > "$log" 2>&1 &
server=$!
trap 'kill $server; rm -f "$log"' EXIT
for _ in $(seq 50); do [ -s "$log" ] && break; sleep 0.1; done

failed=0
says() {
  local name=$1 needle=$2 output
  shift 2
  output=$(timeout 60 "$scry" "$@" 2>&1) || true
  if grep -qF -- "$needle" <<< "$output"; then echo "ok    $name"; else echo "FAIL  $name: $(head -c 200 <<< "$output")"; failed=1; fi
}
says "this machine's public address is refused" "private address" http://$public:8000/index.html
says "its second public address is refused" "private address" http://93.184.216.35:8000/index.html
says "a public server cannot redirect inside" "redirects to a private address" \
  --allow-private "http://$public:8000/to?http://127.0.0.1:8000/index.html"
says "a local server can still redirect locally" "Fish & chips" \
  --allow-private "http://127.0.0.1:8000/to?http://127.0.0.1:8000/index.html"
exit $failed
