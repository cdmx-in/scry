#!/bin/bash
# Run by test.sh inside a network namespace of its own, on Linux: a neighbour is refused however public
# its address looks, and a real public server is read whatever way the routes to it are set up.
# Usage: unshare -n bash neighbours.sh path/to/scry path/to/server.py FOLDER
set -euo pipefail
scry=$1
ip link set lo up

# A second namespace holds everyone else. It is on two links: "near", such as a container network, and
# "out", the way to the internet.
unshare -n sleep 300 &
world=$!
log=$(mktemp)
trap 'kill $(jobs -p); rm -f "$log"' EXIT
for _ in $(seq 50); do [ /proc/$world/ns/net -ef /proc/$$/ns/net ] || break; sleep 0.1; done
there() { nsenter -t $world -n "$@"; }
there ip link set lo up
for link in near out; do
  ip link add name $link type veth peer name $link netns $world
  ip link set $link up
  there ip link set $link up
done
ip addr add 93.184.217.34/24 dev near
there ip addr add 93.184.217.36/24 dev near
ip addr add 2606:2800:220:2::34/64 dev near nodad
there ip addr add 2606:2800:220:2::36/64 dev near nodad
ip addr add 10.9.0.1/24 dev out
there ip addr add 10.9.0.2/24 dev out
ip addr add fd00:9::1/64 dev out nodad
there ip addr add fd00:9::2/64 dev out nodad
there ip addr add 93.184.200.1/32 dev out
there ip addr add 2606:2800:300::1/128 dev out nodad
# The way back to this machine's addresses in the far servers' networks, which it has at the end.
there ip route add 93.184.200.0/24 dev out
there ip route add 2606:2800:300::/40 dev out
near=("http://93.184.217.36:8000" "http://[2606:2800:220:2::36]:8000")
far=("http://93.184.200.1:8000" "http://[2606:2800:300::1]:8000")

python3 -I -u "$2" 127.0.0.1 8000 "$3" > /dev/null 2>&1 &
nsenter -t $world -n python3 -I -u "$2" :: 8000 "$3" > "$log" 2>&1 &
for _ in $(seq 50); do [ -s "$log" ] && break; sleep 0.1; done

failed=0
# says NAME NEEDLE ARGUMENTS...
says() {
  local name=$1 needle=$2 output
  shift 2
  output=$(timeout 60 "$scry" "$@" 2>&1) || true
  if grep -qF -- "$needle" <<< "$output"; then echo "ok    $name"; else echo "FAIL  $name: $(head -c 200 <<< "$output")"; failed=1; fi
}
page="Fish & chips" typed="next to this machine" redirected="redirects to a private address"
# routes ROUTE...: the only ones on "out", besides that to its own network. Each starts with -4 or -6.
routes() {
  local route
  for route in -4 -6; do ip $route route flush dev out proto boot; done
  for route in "$@"; do ip ${route%% *} route add ${route#* } dev out; done
}
# far NAME NEEDLE: what comes of the far servers. The neighbours are refused every time.
far() {
  local v
  for v in 0 1; do
    says "$1: ${far[v]}" "$2" "${far[v]}/index.html"
    says "$1: neighbour ${near[v]} is refused" "$typed" "${near[v]}/index.html"
  done
}

routes "-4 default via 10.9.0.2" "-6 default via fd00:9::2"
far "a router" "$page"
for from in "${far[@]}"; do
  for to in "${near[@]}"; do says "$from cannot redirect to $to" "$redirected" "$from/to?$to/index.html"; done
  says "nor with --allow-private" "$redirected" --allow-private "$from/to?${near[0]}/index.html"
done
for at in "${near[@]}"; do
  says "--allow-private reads neighbour $at" "$page" --allow-private "$at/index.html"
  says "which can redirect to itself" "$page" --allow-private "$at/to?$at/index.html"
  says "but not further inside" "$redirected" --allow-private "$at/to?http://127.0.0.1:8000/index.html"
done
# Without its list of routes, which is in /proc, Scry cannot tell who is a neighbour.
for at in "${far[@]}"; do
  scry=unshare says "with no list of routes, $at is refused" "$typed" \
    -m bash -c 'mount -t tmpfs none /proc && exec "$@"' _ "$scry" "$at/index.html"
done

routes "-4 93.184.200.0/24 via 10.9.0.2" "-6 2606:2800:300::/48 via fd00:9::2"
far "a router for some networks" "$page"
# VPNs often have no gateway.
routes "-4 default" "-6 default"
far "a VPN for everything" "$page"
routes "-4 0.0.0.0/1" "-4 128.0.0.0/1" "-6 ::/1" "-6 8000::/1"
far "a VPN in halves" "$page"
routes "-4 64.0.0.0/3" "-4 93.184.192.0/20" "-6 3000::/4" "-6 2606:2800:300::/40"
far "a VPN that leaves some networks out" "$page"
routes "-4 93.184.192.0/20" "-6 2606:2800:300::/40"
far "a VPN for some networks only" "$typed"

# Neighbours on the link that is also the way to everything else.
routes "-4 default" "-6 default"
ip addr add 93.184.200.2/24 dev out
ip addr add 2606:2800:300:1::2/40 dev out nodad
far "in the same network, with no gateway" "$typed"
ip addr del 93.184.200.2/24 dev out
ip addr del 2606:2800:300:1::2/40 dev out
# Some networks have IPv6 neighbours talk through the router.
routes "-6 default via fd00:9::2"
ip addr add 2606:2800:300::2/128 dev out nodad
says "an IPv6 neighbour behind the router is refused" "$typed" "${far[1]}/index.html"
exit $failed
