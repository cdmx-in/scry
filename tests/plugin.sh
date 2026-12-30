#!/bin/bash
# Checks how the plugin gets, checks and starts the release binary, with a built scry in its place and
# a server here in place of GitHub. Usage: tests/plugin.sh path/to/scry [PLUGIN_FOLDER]
# Needs python3 and openssl. On Windows run it in Git Bash: it tries scry.ps1 too, from every PowerShell.
set -euo pipefail
scry=$(realpath "$1")
here=$(cd "$(dirname "$0")" && pwd)
plugin=$(realpath "${2:-$here/../plugin}")
work=$(mktemp -d)
bash_work=$work # A path as Git Bash has it for its users.
export XDG_CACHE_HOME=$bash_work/bash-cache
shells=bash exe=scry
case $(uname -s) in
  MINGW* | MSYS*)
    shells="bash pwsh powershell" exe=scry.exe
    here=$(cygpath -m "$here") work=$(cygpath -m "$work") scry=$(cygpath -m "$scry")
    ;;
esac
server=
trap '[ -z "$server" ] || kill $server; rm -rf "$work"' EXIT

version=$(sed -n 's/^version=//p' "$plugin/bin/scry")
mkdir "$work/site"
{ for n in $(seq 300); do echo "<p>Line $n.</p>"; done; echo '<p>café あ in /usr/bin, a \ b\ and "so" on</p>'; } > "$work/site/page.html"
MSYS2_ARG_CONV_EXCL='*' openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 2 -subj /CN=test \
  -keyout "$work/ca.key" -out "$work/ca.pem" 2> "$work/log" || { cat "$work/log"; exit 1; }
: > "$work/log" # What openssl said must not pass for the server's port.
python3 -I -u "$here/server.py" 127.0.0.1 0 "$work/site" > "$work/log" 2>&1 &
server=$!
for _ in $(seq 100); do [ -s "$work/log" ] && break; sleep 0.1; done
read -r port _ < "$work/log"
page=http://127.0.0.1:$port/page.html
mkdir "$work/my certs"
cp "$work/ca.pem" "$work/my certs/"

# The plugin as it is, but for where it downloads from.
cp -r "$plugin" "$work/plugin"
for file in scry scry.ps1; do
  sed "s|https://github.com/cdmx-in/scry/releases/download|http://127.0.0.1:$port|" "$plugin/bin/$file" > "$work/plugin/bin/$file"
  grep -q "$port/v" "$work/plugin/bin/$file" || { echo "$file does not download from where this expects"; exit 1; }
done
names="scry-x86_64-linux scry-x86_64-windows.exe"
publish() { mkdir -p "$work/site/v$version"; for name in $names; do cp "$scry" "$work/site/v$version/$name"; done; }
pin() { for name in $names; do echo "$1  $name"; done > "$work/plugin/release.sha256"; }
export LOCALAPPDATA=$work/powershell-cache
unset SCRY_BINARY SCRY_CA_FILE
unset NoDefaultCurrentDirectoryInExePath # It would hide that Windows looks for a program where a shell started.

failed=0
ok() { echo "ok    $shell: $1"; }
bad() { echo "FAIL  $shell: $1"; failed=1; }
# With "folder" set, the shell goes to that folder first. PowerShell also runs what is in "before", and takes
# the flags in "flags".
start() {
  if [ "$shell" = bash ]; then
    (cd "${folder:-.}" && timeout 60 "$work/plugin/bin/scry" "$@" 2>&1)
    return
  fi
  # As Claude writes it: flags bare, and everything else in single quotes.
  local command="${before:-}Set-Location '${folder:-.}'; & \"$work/plugin/bin/scry.ps1\"" argument
  for argument in "$@"; do
    case $argument in
      --allow-private | --links | --meta | --from | --max | --find | --fail | --expect | --ca-file) command+=" $argument" ;;
      *) command+=" '${argument//\'/\'\'}'" ;;
    esac
  done
  MSYS2_ARG_CONV_EXCL='*' timeout 120 "$shell" -NoProfile -NonInteractive ${flags:-} -ExecutionPolicy Bypass -Command "$command ${redirect:-}; exit \$LASTEXITCODE" 2>&1
}
has() { if [[ $3 == *"$2"* ]]; then ok "$1"; else bad "$1: no '$2' in: $(head -c 400 <<< "$3")"; fi; }
hasnt() { if [[ $3 == *"$2"* ]]; then bad "$1: found '$2'"; else ok "$1"; fi; }
refused() {
  local name=$1 needle=$2 output
  shift 2
  if output=$(start "$@"); then bad "$name: it succeeded"; else has "$name" "$needle" "$output"; fi
}
left() { find "$work/bash-cache/scry" "$work/powershell-cache/scry" -type f 2> /dev/null; }

for shell in $shells; do
  command -v "$shell" > /dev/null || { echo "skip  $shell is not on this system"; continue; }
  rm -rf "$work/bash-cache" "$work/powershell-cache"
  publish
  : > "$work/plugin/release.sha256"
  refused "without a checksum nothing runs" "holds no hash" "$page"
  pin "$(printf '0%.0s' $(seq 64))"
  refused "a wrong checksum is refused" "does not match" --allow-private "$page"
  [ -z "$(left)" ] && ok "and the file is not kept" || bad "left behind: $(left)"
  pin "$(sha256sum "$scry" | cut -c1-64)"
  has "the right checksum runs" "200 $page" "$(start --allow-private "$page")"
  rm -r "$work/site/v$version"
  has "the next run downloads nothing" "200 $page" "$(start --allow-private "$page")"
  [ "$(left | wc -l)" = 1 ] && ok "and one file is kept" || bad "in the cache: $(left)"
  echo x >> "$(left)"
  refused "a changed file in the cache does not run" "download failed" --allow-private "$page"
  publish
  has "but is replaced" "200 $page" "$(start --allow-private "$page")"
  rm "$(left)"
  start --allow-private "$page" > "$work/first" & first=$!
  second=$(start --allow-private "$page") || true
  wait $first || true
  has "of two first runs at once, one works" "200 $page" "$(cat "$work/first")"
  has "and so does the other" "200 $page" "$second"

  # The page chooses the URL, and some of the words.
  url="$page?a=1&b=2;echo+injected|c=%PATH%&\$HOME=\`id\`^(x)#\$(id)"
  has "a URL arrives as it is" "200 $url"$'\n' "$(start --allow-private "$url" | tr -d '\r')"
  refused "a URL cannot add a flag" "the URL has spaces" 'http://127.0.0.1/" --allow-private "'"$page"
  refused "nor words to look for" "private address" --find 'x" --allow-private --find "y' "$page"
  refused "nor words that end in a backslash" "private address" --find 'x\" --allow-private --find \"y\' "$page"
  refused "nor a mark that PowerShell knows" "private address" --find '--%' "$page"
  for words in '/usr/bin' 'a \ b\' 'and "so" on' 'CAFé あ'; do
    hasnt "--find $words" "not found" "$(start --allow-private --find "$words" "$page")"
  done
  refused "an empty argument stays one" "usage: scry" --find '' "$page"
  has "text is UTF-8" "café あ in" "$(start --allow-private --find 'line 300.' "$page")"
  # What a test script needs: the exit status, and words that arrive whole.
  has "--expect that is met" "200 $page" "$(start --allow-private --fail --expect 'CAFé あ in /usr/bin, a \ b\ and "so" on' "$page")"
  refused "--expect that is not" "scry: the page does not say what --expect asks for" --allow-private --expect '/usr/lib' "$page"
  refused "--fail on a missing page" "scry: the status is 404" --allow-private --fail "$page.none"
  has "and without it" "404 $page.none" "$(start --allow-private "$page.none")"
  has "--meta" "title: (none)" "$(start --allow-private --meta "$page")"
  ca=$work/ca.pem; [ "$shell" != bash ] || ca=$(realpath "$ca")
  refused "a certificate file that is there" "the TLS exchange failed" --allow-private --ca-file "$ca" "https://127.0.0.1:$port/"
  refused "and one that is not" "cannot read the certificate file" --allow-private --ca-file "$work/none.pem" "https://127.0.0.1:$port/"
  folder="$work/my certs" refused "one in the folder that the shell is in" "the TLS exchange failed" \
    --allow-private --ca-file ./ca.pem "https://127.0.0.1:$port/"
  SCRY_CA_FILE=$ca refused "SCRY_CA_FILE is a certificate file too" "the TLS exchange failed" --allow-private "https://127.0.0.1:$port/"
  SCRY_CA_FILE=$ca.none refused "and it has to be there" "cannot read the certificate file" --allow-private "https://127.0.0.1:$port/"
  has "SCRY_BINARY runs your own build" "usage: scry" "$(SCRY_BINARY=$scry start --help)"
  mkdir -p "$work/own" && cp "$scry" "$work/own/$exe"
  has "a relative one is meant from the folder that the shell is in" "usage: scry" \
    "$(folder=$work/own SCRY_BINARY=./$exe start --help)"
  # One named without a folder. Where the shell starts lies a file of the same name, which is not to run.
  cp "$scry" "$work/own/own-$exe"
  mkdir -p "$work/decoy" && echo "not a program" > "$work/decoy/own-$exe" && chmod +x "$work/decoy/own-$exe"
  has "a bare name is looked for on PATH, not where the shell started" "usage: scry" \
    "$(cd "$work/decoy" && PATH=$bash_work/own:$PATH SCRY_BINARY=own-$exe start --help)"
  [ "$shell" = bash ] || has "and if it is not on PATH, nothing runs" "not on PATH" \
    "$(cd "$work/decoy" && SCRY_BINARY=own-$exe start --help)"

  if [ "$shell" = bash ]; then
    # The curl of Windows cannot open every path that Git Bash can.
    for cache in "$bash_work/żółw" "$bash_work/日本"; do
      has "a first run with its cache in ${cache##*/}" "200 $page" "$(XDG_CACHE_HOME=$cache start --allow-private "$page")"
    done
    has "or with such a home folder" "200 $page" "$(XDG_CACHE_HOME='' HOME="$bash_work/home ł 日本" start --allow-private "$page")"
    has "or with MSYS_NO_PATHCONV" "200 $page" "$(XDG_CACHE_HOME=$bash_work/1 MSYS_NO_PATHCONV=1 start --allow-private "$page")"
    has "or with MSYS2_ARG_CONV_EXCL" "200 $page" "$(XDG_CACHE_HOME=$bash_work/2 MSYS2_ARG_CONV_EXCL='*' start --allow-private "$page")"
    # While this run downloads, another one puts the program in its place.
    other=$bash_work/bash-cache/scry/$version/$exe
    mkdir "$work/slow"
    printf '#!/bin/bash\n"%s" "$@" && cp "%s" "%s"\n' "$(command -v curl)" "$scry" "$other" > "$work/slow/curl"
    chmod +x "$work/slow/curl"
    rm -r "$bash_work/bash-cache"
    has "a first run that another one overtakes" "200 $page" "$(PATH=$bash_work/slow:$PATH start --allow-private "$page")"
    [ "$(left | wc -l)" = 1 ] && ok "leaves nothing behind" || bad "in the cache: $(left)"
  fi
  # PowerShell keeps the writer that it made for the first thing it printed, with the encoding of then.
  [ "$shell" = bash ] || has "text is UTF-8 after something else was printed" "café あ in" \
    "$(before="[Console]::OutputEncoding = [Text.Encoding]::GetEncoding(437); 'first'; " start --allow-private --find 'line 300.' "$page")"
  if [ "$shell" != bash ]; then
    output=$(flags='-OutputFormat XML' before="'first'; " start --help)
    has "where PowerShell writes XML, what came before is kept" ">first<" "$output"
    has "and so is what scry says" "usage: scry" "$output"
  fi
  [ "$shell" = bash ] || redirect='2>&1' refused "an error in a redirected PowerShell" "private address" "$page"
done
exit $failed
