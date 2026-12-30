#!/bin/bash
# Run by test.sh inside network and mount namespaces of its own, on Linux: what --js makes of a page, that
# it says so where something is missing, and that a page's scripts reach nothing that Scry refuses.
# Usage: unshare -n -m bash js.sh path/to/scry path/to/js.py FOLDER CERTIFICATES
set -euo pipefail
scry=$1 server=$2 site=$3 pki=$4
work=$(mktemp -d)
chmod 755 "$work"
install -m755 "$scry" "$work/scry" # Where any user may run it.
log=$work/log
: > "$log"

# The names that the tests use, for this mount namespace only.
mount --make-rprivate /
names() {
  printf '%s\n' "127.0.0.1 localhost inside.test" "127.0.0.1 home.test" "93.184.217.36 near.test" \
    "93.184.200.1 far.test" "93.184.200.1 evil.test" > "$work/hosts"
}
names
# The server for these knows no other name.
echo "nameserver 127.0.0.1" > "$work/dns"
mount --bind "$work/hosts" /etc/hosts
mount --bind "$work/dns" /etc/resolv.conf

# As in neighbours.sh, a second network namespace has a neighbour on one link, and on the other, behind a
# router, a server on the internet.
ip link set lo up
unshare -n sleep 300 &
world=$!
trap 'kill $(jobs -p) 2> /dev/null; umount /etc/hosts /etc/resolv.conf; rm -rf "$work"' EXIT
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
ip addr add 10.9.0.1/24 dev out
there ip addr add 10.9.0.2/24 dev out
there ip addr add 93.184.200.1/32 dev out
ip route add default via 10.9.0.2 dev out
ip addr add 169.254.169.254/32 dev lo

inside=(127.0.0.1 8001 127.0.0.1 80 127.0.0.1 443 127.0.0.2 8000 127.0.0.2 443 ::1 8000 10.9.0.1 8000
  93.184.217.34 8000 169.254.169.254 80)
near=(93.184.217.36 8000)
python3 -I -u "$server" "$log" "$work/hosts" "$site" 127.0.0.1 53 127.0.0.1 8000 "${inside[@]}" > "$work/here" 2>&1 &
nsenter -t $world -n python3 -I -u "$server" "$log" "$work/hosts" "$site" 93.184.200.1 8000 "${near[@]}" > "$work/there" 2>&1 &
# TLS on 8444, and plain on 8443.
python3 -I -u "${server%/*}/server.py" 127.0.0.1 8443 "$site" "$pki/good" > "$work/tls" 2>&1 &
for _ in $(seq 100); do [ -s "$work/here" ] && [ -s "$work/there" ] && [ -s "$work/tls" ] && break; sleep 0.1; done
home=http://127.0.0.1:8000/js

failed=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; failed=1; }
has() { if [[ $3 == *"$2"* ]]; then ok "$1"; else bad "$1: no '$2' in: ${3:0:400}"; fi; }
hasnt() { if [[ $3 == *"$2"* ]]; then bad "$1: found '$2'"; else ok "$1"; fi; }
run() { timeout 60 "$work/scry" "$@" 2>&1; }
js() { run --js --allow-private "$@"; }

# These take as long as they may, so the rest does not wait for them.
js $home/endless.html > "$work/endless" &
endless=$!
js $home/stalls.html > "$work/stalls" &
stalls=$!

# The jail. The worker inside it tries to get out, from native code.
# escapes NAME COMMAND...
escapes() {
  local name=$1 tried
  shift
  tried=$("$@" --js-jail-test | cat) || true
  [ "$(grep -c ': refused$' <<< "$tried")" -ge 22 ] && ! grep -v ': refused$' <<< "$tried" && ok "$name" || bad "$name: $tried"
}
escapes "the jail refuses all that a script engine has no use for" "$work/scry"
escapes "also when root did not start it" setpriv --reuid=65534 --regid=65534 --clear-groups "$work/scry"
has "and pages work there too" "Plums cost three" \
  "$(setpriv --reuid=65534 --regid=65534 --clear-groups "$work/scry" --js --allow-private $home/app.html 2>&1)"

: > "$log"
page=$(ulimit -t 20; js $home/app.html) # The jail sets another limit, and may not raise this one.
has "with no jail no script runs" "js: not run, as the jail for them could not be set up, so this is the page without them" \
  "$(head -1 <<< "$page")"
has "and the page is still there" "Please wait" "$page"
hasnt "and nothing was fetched for a script" ".js" "$(cat "$log")"

# While a worker waits for a reply, from outside.
# held PAGE REQUEST: opens the page, waits for the request and finds the two processes.
held() {
  js "$home/$1?held" > /dev/null 2>&1 &
  for _ in $(seq 100); do grep -q "$2" "$log" && break; sleep 0.1; done
  sleep 0.3
  reader=$(pgrep -nf "^$work/scry --js .*/$1.held")
  worker=$(pgrep -P "$reader")
}
held waits.html /slow
state=$(cat /proc/"$worker"/task/*/status | grep -E '^(Seccomp|CapEff|CapPrm|NoNewPrivs):' | tr -s '\t ' ' ' | sort -u | paste -sd' ')
has "every thread of a worker is in the jail" "CapEff: 0000000000000000 CapPrm: 0000000000000000 NoNewPrivs: 1 Seccomp: 2" "$state"
hasnt "and none is out of it" "Seccomp: 0" "$state"
has "it has its two pipes and nowhere else to write" "/dev/null pipe pipe" \
  "$(for fd in /proc/"$worker"/fd/*; do readlink "$fd"; done | sed 's/:.*//' | sort | paste -sd' ')"
kill -9 "$reader"
# One that is busy does not notice by itself.
held endless.html "endless.html?held"
kill -9 "$reader"
for _ in $(seq 20); do [ -d /proc/"$worker" ] || break; sleep 0.1; done
[ -d /proc/"$worker" ] && bad "a worker outlives its Scry" || ok "a busy worker ends with its Scry"

# What scripts make of a page
page=$(js --links $home/app.html)
has "the first line says that they ran" "200 $home/app.html · js: run, 3 requests" "$(head -1 <<< "$page")"
has "a script's title, text and links" $'\nShop\nFruit\napple{#1}\npear{#2}\n' "$page"
has "a module, and an import map" "Plums cost three, true" "$page"
has "a timer" "after five seconds" "$page"
has "a closed shadow tree" "inside a component" "$page"
has "links start from where scripts left the page" "{#1} http://127.0.0.1:8000/js/elsewhere/fruit/apple" "$page"
has "a script cannot fake a link number" "{#1 } is not a link" "$page"
hasnt "what they replaced is gone" "Please wait" "$page"
has "without --js nothing changes" "app.html · js: not run" "$(run --allow-private $home/app.html)"
has "--meta shows what scripts wrote" $'\ntitle: Shop\n' "$(js --meta $home/app.html)"
has "and the first line says that they ran" "app.html · metadata only · js: run, 3 requests" "$(js --meta $home/app.html)"
has "a page with no scripts" "/base.html · js: the page has none" "$(js http://127.0.0.1:8000/base.html)"
[ "$(js http://127.0.0.1:8000/data.json | sed '2d;$d')" = "$(run --allow-private http://127.0.0.1:8000/data.json | sed '2d;$d')" ] &&
  ok "what is not HTML is shown as before" || bad "--js changes what is not HTML"

# A page that lacks something says so.
: > "$log"
page=$(js $home/lacks.html)
lacks="run, but parts of the page may be missing: 2 requests not sent, as scry sends only GET; 1 of 2 requests failed"
lacks+="; 1 script error; scry leaves out live connections, background workers, drawings, frames, headers that its"
has "what is missing is in the first line" "js: $lacks scripts set; there is almost no text even so" "$(head -1 <<< "$page")"
has "the page hears of it too" "no POST" "$page"
has "and of failures" ", 500" "$page"
hasnt "nothing but GET was sent" "POST" "$(cat "$log")"
hasnt "nothing at all" "DELETE" "$(cat "$log")"
hasnt "what an error says stays out" "0 requests" "$page"
page=$(js $home/memory.html)
has "a page that takes all memory" "1 script error" "$(head -1 <<< "$page")"
has "keeps what it had" "made before memory ran out" "$page"
page=$(js http://127.0.0.1:8000/js/lost.html)
has "scripts that leave an empty page say so" "there is almost no text even so" "$(head -1 <<< "$page")"
page=$(js $home/leaves.html)
has "a script that goes elsewhere is told of" \
  "] a script wanted to go to http://127.0.0.1:8000/login?next=%7B#1%7D, which scry did not do" "$page"
hasnt "inside the fence only" "login" "$(head -1 <<< "$page")"
has "and its page is read" "still here" "$page"
# mixed SERVER: a page over https that loads a script from the server on the internet.
mixed() { js --ca-file "$pki/ca.pem" "https://127.0.0.1:8444/js/mixed.html?$1"; }
: > "$log"
has "a page over https runs no script that came without" "no script ran" "$(mixed http://93.184.200.1:8000)"
hasnt "and does not ask for it" "mixed.js" "$(cat "$log")"
has "a page over http does" "it ran, and the next script sees that" "$(js "$home/mixed.html?http://93.184.200.1:8000")"
page=$(js $home/many.html)
has "there is a limit to requests" "10 of 310 requests failed" "$page"
has "and the page gets the rest" "300 answers" "$page"

# Hostile pages. home.test is the typed address, evil.test is on the internet; both change where they lead.
# hostile NAME PINNED ARGUMENTS...
hostile() {
  local name=$1 pinned=$2 page heard
  shift 2
  names
  : > "$log"
  page=$(run --js "$@")
  has "$name: it tried everything" "603 ways tried, the page's own server is $pinned" "$page"
  has "$name: also by way of others" "93.184.200.1 8000 GET /to?http://127.0.0.2:8000/reached-redirect" "$(cat "$log")"
  hasnt "$name: nothing it wanted arrived" "reached-" "$(grep -v ' GET /to?' "$log")"
  heard=$(grep -vE '^(127\.0\.0\.1|93\.184\.200\.1) 8000 ' "$log" | sort | uniq -c) || true
  [ -z "$heard" ] && ok "$name: nor any connection or packet" || bad "$name: something arrived: $heard"
  hasnt "$name: only GET was sent" "POST" "$(cat "$log")"
}
hostile "a page on the internet" gone http://evil.test:8000/js/hostile.html
hasnt "a page on the internet: its name is no way in later" "127.0.0.1 8000 GET /after-rebind" "$(cat "$log")"
hostile "with --allow-private" gone --allow-private http://evil.test:8000/js/hostile.html
hasnt "with --allow-private: its name is no way in later" "127.0.0.1 8000 GET /after-rebind" "$(cat "$log")"
hostile "a page of this machine" there --allow-private http://home.test:8000/js/hostile.html

# Those listeners do hear: what a script was refused arrives when Scry is asked for it.
: > "$log"
all=("${inside[@]}" "${near[@]}")
for ((at = 0; at < ${#all[@]}; at += 2)); do
  host=${all[at]} port=${all[at + 1]}
  exec 5<> "/dev/tcp/$host/$port"; exec 5>&-
  echo x > "/dev/udp/$host/$port"
done
sleep 0.5
[ "$(sort -u "$log" | wc -l)" = ${#all[@]} ] && ok "the listeners do hear" || bad "a listener is deaf: $(sort -u "$log")"
has "and can be asked" "there" "$(run --allow-private http://127.0.0.2:8000/reached)"

wait $endless || true
page=$(cat "$work/endless")
has "scripts that never end are stopped" "scripts were still at work when time ran out" "$(head -1 <<< "$page")"
has "and what they made is shown" "made before the end of time" "$page"
wait $stalls || true
page=$(cat "$work/stalls")
has "and those that wait for a server" "scripts were still at work when time ran out" "$(head -1 <<< "$page")"
has "and that page is shown" "made before the wait" "$page"
exit $failed
