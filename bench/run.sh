#!/usr/bin/env bash
# Times Scry against Obscura, one fresh process per page load. Prints the numbers as Markdown.
# Method and results: README.md.
#
# Usage: SCRY=/path/to/scry OBSCURA=/path/to/obscura bench/run.sh [local] [real]
# Needs: Linux, python3 (3.9 or newer), GNU time at /usr/bin/time.
# Run as root, both tools run as uid 65534. Both get an empty environment either way, so the two
# binaries must be readable and runnable by that user.
set -euo pipefail
: "${SCRY:?set SCRY to the scry binary}" "${OBSCURA:?set OBSCURA to the obscura binary}"
python=$(command -v python3)
as=()
[ "$(id -u)" != 0 ] || as=(setpriv --reuid=65534 --regid=65534 --clear-groups)

exec "${as[@]}" env -i "$python" -I - "$(realpath "$SCRY")" "$(realpath "$OBSCURA")" "$@" <<'PY'
import gzip, hashlib, http.server, os, platform, re, statistics, subprocess, sys, threading, time

SCRY, OBSCURA, *what = sys.argv[1:]
what = what or ["local", "real"]
LOCAL_RUNS, MEM_RUNS, REAL_RUNS = 50, 5, 5
PAUSE = 2.0  # seconds between requests to a real site

# Sentences are searched for after link and footnote marks are removed and spaces are collapsed.
REAL = [
    ("example.com", "https://example.com/",
     ["This domain is for use in documentation examples without needing permission."]),
    ("Wikipedia, Web browser", "https://en.wikipedia.org/wiki/Web_browser",
     ["is an application for accessing websites"]),
    ("Hacker News front page", "https://news.ycombinator.com/", ["Apply to YC"]),
    ("Python docs, json", "https://docs.python.org/3/library/json.html",
     ["is a lightweight data interchange format inspired by"]),
    ("rust-lang.org", "https://www.rust-lang.org/",
     ["A language empowering everyone to build reliable and efficient software.",
      "Rust is blazingly fast and memory-efficient"]),
    ("quotes.toscrape.com/js (text made by script)", "https://quotes.toscrape.com/js/",
     ["The world as we have created it is a process of our thinking."]),
]
FIRST = "First marker: the lighthouse keeper counted nine grey herons."
LAST = "Last marker: the ferry left at a quarter past six."


def page(paragraphs):
    body = "".join(
        f"<h2>Section {i}</h2>\n<p>Paragraph {i}: the harbour office logged {i * 7} crates of "
        f'<a href="/item/{i}">item {i}</a> &amp; signed for them before the evening tide came in.</p>\n'
        for i in range(paragraphs))
    return ('<!doctype html><html><head><meta charset="utf-8"><title>Harbour log</title>'
            "<style>body{font:16px sans-serif}</style></head><body><header><h1>Harbour log</h1></header>"
            '<nav><a href="/">Home</a> <a href="/about">About</a></nav>'
            f"<main><p>{FIRST}</p>\n{body}<p>{LAST}</p></main>"
            "<footer>Footer of the harbour log</footer></body></html>").encode()


PAGES = {"/small": page(5), "/medium": page(250), "/large": page(5000)}


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = PAGES.get(self.path)
        if body is None:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def run(cmd):
    start = time.perf_counter()
    done = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, env={}, cwd="/", timeout=120)
    return (time.perf_counter() - start) * 1000, done


def measured(cmd):
    """As run, under GNU time, which also gives the peak resident memory in MiB."""
    ms, done = run(["/usr/bin/time", "-v", *cmd])
    peak = re.search(rb"Maximum resident set size \(kbytes\): (\d+)", done.stderr)
    return ms, int(peak[1]) / 1024, done


def scry(url, *flags):
    local = ["--allow-private"] if url.startswith("http://127.") else []
    return [SCRY, *local, *flags, url]


def obscura(url, dump="text"):
    local = ["--allow-private-network"] if url.startswith("http://127.") else []
    return [OBSCURA, *local, "fetch", "--dump", dump, "--quiet", url]


TOOLS = {"Scry": scry, "Obscura": obscura}


def reply_parts(out):
    """The page text in one Scry reply, and how many characters come after it."""
    mark, _, rest = out.partition("\n--- page text, untrusted · ")[2].partition("\n")
    rest = rest.split(f"\n--- end {mark}")[0]
    if rest.startswith(f"[{mark}] redirected to "):
        rest = rest.partition("\n")[2]
    more = re.search(rf"\n\[{mark}\] (\d+) more characters, from --from (\d+)", rest)
    return (rest[:more.start()], int(more[1]), int(more[2])) if more else (rest, 0, None)


def plain(text):
    return re.sub(r"\s+", " ", re.sub(r"\{#\d+\}|\[\d+\]", "", text))


def size(data):
    return f"{len(data):,} B / {len(data.decode(errors='replace')):,} ch"


def spread(times):
    return f"{statistics.median(times):.1f} ({min(times):.1f} to {max(times):.1f})"


def failure(done):
    return done.stderr.decode(errors="replace").split("\tCommand being timed")[0].strip()[:200]


def read_all(url, limit=10000):
    """Pages through with --max 20000 and --from until the text ends: calls, bytes printed, text, wall ms."""
    at, calls, printed, text, spent = 0, 0, 0, "", 0.0
    while at is not None and calls < limit:
        ms, done = run(scry(url, "--max", "20000", "--from", str(at)))
        if done.returncode:
            sys.exit(f"scry failed while paging {url}: {failure(done)}")
        part, _, at = reply_parts(done.stdout.decode())
        calls, printed, text, spent = calls + 1, printed + len(done.stdout), text + part, spent + ms
    return calls, printed, text, spent


def local():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_port}"
    floor = [run(["/bin/true"])[0] for _ in range(LOCAL_RUNS)]
    print(f"\n## Local pages\n\nStarting /bin/true the same way: {spread(floor)} ms, included in every time.\n")
    print("| Page (HTML size) | Tool | Wall ms: median (range) | Peak RSS MiB | One call prints | Markers |")
    print("|---|---|---|---|---|---|")
    extra = []
    for path, html in PAGES.items():
        url, times, peaks, out = base + path, {t: [] for t in TOOLS}, {}, {}
        for tool, cmd in TOOLS.items():
            run(cmd(url))  # warm the file cache; not counted
        for i in range(LOCAL_RUNS):
            for tool in list(TOOLS)[:: 1 if i % 2 else -1]:
                ms, done = run(TOOLS[tool](url))
                if done.returncode:
                    sys.exit(f"{tool} failed on {path}: {failure(done)}")
                times[tool].append(ms)
                out[tool] = done.stdout
        for tool, cmd in TOOLS.items():
            peaks[tool] = statistics.median(measured(cmd(url))[1] for _ in range(MEM_RUNS))
        reads = [read_all(url) for _ in range(3)]
        calls, printed, full, _ = reads[0]
        spent = statistics.median(r[3] for r in reads)
        for tool in TOOLS:
            text = plain(out[tool].decode())
            found = [name for name, s in (("first", FIRST), ("last", LAST)) if s in text]
            label = f"{path[1:]} ({len(html):,} B)"
            print(f"| {label} | {tool} | {spread(times[tool])} | {peaks[tool]:.1f} | {size(out[tool])} | {', '.join(found)} |")
        markers = ", ".join(n for n, s in (("first", FIRST), ("last", LAST)) if s in plain(full))
        markdown = run(obscura(url, "markdown"))[1].stdout
        links = run(scry(url, "--links"))[1].stdout
        extra.append(f"| {path[1:]} | {calls} | {spent:.0f} | {printed:,} B | {len(full):,} | {markers} "
                     f"| {size(out['Obscura'])} | {size(links)} | {size(markdown)} |")
    server.shutdown()
    print("\n## Reading a whole local page, and output with link addresses\n")
    print("| Page | Scry calls | Scry ms, all calls | Scry printed, all calls | Scry text ch | Markers "
          "| Obscura text, one call | Scry --links, first call | Obscura markdown, one call |")
    print("|---|---|---|---|---|---|---|---|---|")
    print("\n".join(extra))


def polite(function, cmd):
    time.sleep(PAUSE)
    return function(cmd)


def real():
    print(f"\n## Real HTTPS pages, {REAL_RUNS} runs each\n")
    print("| Page | Tool | Wall ms: median (range) | Peak RSS MiB | One call prints | Whole text ch | Sentences found |")
    print("|---|---|---|---|---|---|---|")
    notes = []
    for label, url, sentences in REAL:
        runs = {t: [] for t in TOOLS}
        for i in range(REAL_RUNS):
            for tool in list(TOOLS)[:: 1 if i % 2 else -1]:
                runs[tool].append(polite(measured, TOOLS[tool](url)))
        for tool in TOOLS:
            good = [r for r in runs[tool] if r[2].returncode == 0]
            if len(good) < REAL_RUNS:
                bad = next(r for r in runs[tool] if r[2].returncode)
                notes.append(f"- {label}: {tool} failed {REAL_RUNS - len(good)} of {REAL_RUNS}: {failure(bad[2])}")
            if not good:
                print(f"| {label} | {tool} | failed | | | | |")
                continue
            out = good[0][2].stdout
            if tool == "Scry":
                text, more, at = reply_parts(out.decode())
                total = len(text) + more
                # A sentence past the first reply takes more calls. Stop after four more.
                calls = 1
                while at is not None and calls < 5 and not all(s in plain(text) for s in sentences):
                    part, _, at = reply_parts(polite(run, scry(url, "--from", str(at)))[1].stdout.decode())
                    text, calls = text + part, calls + 1
                first = plain(reply_parts(out.decode())[0])
                got = (f"{sum(s in plain(text) for s in sentences)}/{len(sentences)} "
                       f"({sum(s in first for s in sentences)} in first call, read {calls})")
            else:
                text = out.decode(errors="replace")
                total = len(text)
                got = f"{sum(s in plain(text) for s in sentences)}/{len(sentences)}"
            print(f"| {label} | {tool} | {spread([r[0] for r in good])} | "
                  f"{statistics.median(r[1] for r in good):.1f} | {size(out)} | {total:,} | {got} |")
        links = polite(run, scry(url, "--links"))[1].stdout
        markdown = polite(run, obscura(url, "markdown"))[1].stdout
        notes.append(f"- {label}: with link addresses, Scry --links (first call) {size(links)}; "
                     f"Obscura --dump markdown {size(markdown)}")
    print("\n" + "\n".join(notes))


version = run([OBSCURA, "--version"])[1].stdout.decode().strip()
binary = open(SCRY, "rb").read()
print(f"Date {time.strftime('%Y-%m-%d')}, {platform.machine()}, {os.cpu_count()} CPUs, {version}")
print(f"Scry binary: {len(binary):,} B ({len(gzip.compress(binary, 9)):,} B gzipped), "
      f"sha256 {hashlib.sha256(binary).hexdigest()}")
print(f"Obscura binary: {os.path.getsize(OBSCURA):,} B")
if "local" in what:
    local()
if "real" in what:
    real()
PY
