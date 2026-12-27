# Scry and Obscura, measured

Scry 0.2.0 against [Obscura](https://github.com/h4ckf0r0day/obscura) v0.2.9 on one job: fetch a page and print its text. Measured on 2026-12-27.

## In short

- **Memory:** Scry peaked at 1.8 to 5.2 MiB, Obscura at 28 to 62 MiB.
- **Time, local static pages:** Scry took 3.3 to 12.1 ms a call, Obscura 13 to 35 ms.
- **Time, real pages:** Scry was faster on all five that both tools could read.
- **JavaScript:** Scry (0.2, before it had `--js`) **could not read** the page whose text is made by a script. Obscura could.
- **Whole long pages:** Scry **loses badly**. Our 879 KB page took Scry 35 calls and 0.43 s, and Obscura one call and 35 ms.
- **Output size:** one Scry call prints less because it stops at 4,000 characters unless asked for more. Its text is not tighter: over a whole page it was usually longer than Obscura's.

## What ran

| | Scry | Obscura |
|---|---|---|
| Version | 0.2.0, the release binary (built from a clean clone), SHA-256 `31f8f73788d60aef…` | v0.2.9 (`96b4956`), `obscura-x86_64-linux-no-render.tar.gz`, checked against the release's `SHA256SUMS` |
| Command | `scry URL` | `obscura fetch --dump text --quiet URL` |
| Loopback | `--allow-private` | `--allow-private-network` |
| Program size | 3.2 MB (1.2 MB gzipped) | 60.8 MB; the download is 44.1 MB and also holds a 58.1 MB `obscura-worker`, which `fetch` ran without |

Obscura ran with its defaults (`--wait-until load`, no `--wait`).

Machine: x86-64 Linux with 32 CPUs, not reserved for benchmarking, and busy with other work during the run (load about 10 to 16).

## Method

- Every load is a new process. The program files were already in the operating system's cache.
- Both tools ran as an unprivileged user with an empty environment, taking turns, with the order swapped each round.
- **Local pages:** three generated static pages of different sizes, served on `127.0.0.1`. Times are medians of 50 runs, memory the median of 5 more under GNU `time -v`.
- **Real pages:** 5 runs each, 2 seconds apart, under GNU `time -v`, which gave both time and memory.
- **Is the text right?** We looked for known sentences, ignoring link and footnote numbers. On local pages: the first and last paragraph.

Times are milliseconds, median (lowest to highest). Memory is peak resident size in MiB. Output is what reached standard output.

## Local pages

| HTML size | Scry ms | Obscura ms | Scry MiB | Obscura MiB | Scry, one call | Obscura |
|---|---|---|---|---|---|---|
| 1.2 KB | 3.3 (1.8 to 4.5) | 12.9 (10.9 to 16.2) | 1.8 | 28.0 | 903 B | 722 B |
| 43 KB | 4.1 (2.4 to 5.3) | 14.0 (12.0 to 16.6) | 2.0 | 28.2 | 4,164 B, cut | 32,124 B |
| 879 KB | 12.1 (11.0 to 28.3) | 35.2 (32.7 to 92.0) | 5.2 | 37.6 | 4,164 B, cut | 665,195 B |

Every time includes starting a process from the test harness, about 1.5 ms (measured with `/bin/true`).

**Reading the whole page** (Scry pages through with `--max 20000` and `--from`, downloading the page again on each call):

| HTML size | Scry | Obscura |
|---|---|---|
| 1.2 KB | 1 call, 4 ms, 903 B | 1 call, 13 ms, 722 B |
| 43 KB | 2 calls, 7 ms, 33,357 B | 1 call, 14 ms, 32,124 B |
| 879 KB | 35 calls, 429 ms, 694,899 B | 1 call, 35 ms, 665,195 B |

For an agent, each of those calls is also a tool call. To find one thing in a long page, `--find` takes one call; it is not measured here.

## Real pages

| Page | Scry ms | Obscura ms | Scry MiB | Obscura MiB | Scry, one call | Obscura | Sentences found, Scry | Obscura |
|---|---|---|---|---|---|---|---|---|
| [example.com](https://example.com/) | **56** (55 to 58) | 91 (86 to 131) | 3.0 | 29.0 | 322 B | 1,302 B | 1 of 1 | 1 of 1 |
| [Wikipedia: Web browser](https://en.wikipedia.org/wiki/Web_browser) | **539** (513 to 556) | 1,529 (1,453 to 1,844) | 4.2 | 61.5 | 4,763 B, cut | 28,532 B | 1 of 1 | 1 of 1 |
| [Hacker News](https://news.ycombinator.com/) | **1,047** (1,019 to 2,072) | 1,285 (1,273 to 1,418) | 3.2 | 34.5 | 4,165 B, cut | 4,207 B | 1 of 1, in the second call | 1 of 1 |
| [Python docs: json](https://docs.python.org/3/library/json.html) | **71** (66 to 472) | 1,198 (1,164 to 1,313) | 3.5 | 45.8 | 4,199 B, cut | 27,782 B | 1 of 1 | 1 of 1 |
| [rust-lang.org](https://www.rust-lang.org/) | **95** (93 to 292) | 214 (189 to 746) | 3.0 | 44.5 | 3,887 B | 2,704 B | 2 of 2 | **1 of 2** |
| [quotes.toscrape.com/js](https://quotes.toscrape.com/js/) | 711 (710 to 717) | 2,020 (2,012 to 2,030) | 3.2 | 36.8 | 277 B | 1,499 B | **0 of 1** | 1 of 1 |

The last page is a practice site for scrapers, chosen because a script writes its content. Scry's shorter time there does not count: it did not get the content.

With link addresses (one extra run each):

| Page | `scry --links`, first call | `obscura fetch --dump markdown`, whole page |
|---|---|---|
| example.com | 322 B | 1,344 B |
| Wikipedia | 8,800 B | 102,283 B |
| Hacker News | 8,188 B | 9,570 B |
| Python docs | 6,528 B | 38,325 B |
| rust-lang.org | 5,435 B | 7,248 B |
| quotes.toscrape.com/js | 458 B | 1,796 B |

### Behind the numbers

- **Whole text of a page, in characters, Scry then Obscura:** Wikipedia 37,114 and 28,170; Python docs 28,081 and 27,502; Hacker News 5,367 and 4,173; rust-lang.org 3,651 and 2,694 (without its headline, see below); example.com 171 and 918; the script-made page 111 and 1,458.
- **Obscura's text output leaves out `title`, `header`, `nav`, `aside` and `footer` elements** (seen on a test page). That removes clutter. On rust-lang.org it also removed the headline, which sits in a `header`.
- **Scry keeps that clutter and counts it against its 4,000 characters.** On Wikipedia, about 2,600 characters of the first call were menus and the language list before the article began. Obscura reached the same sentence after about 200.
- example.com runs a script that adds the sentence in other languages, so Obscura printed more.
- Obscura also fetches a page's stylesheets and scripts (seen on a test page) and runs the scripts. Scry makes one request, plus redirects. We did not break down where either tool's time goes.

## What one can do and the other cannot

Compared with `obscura fetch`. What is marked "per its help" was not tried.

**Only Obscura:**

- Runs JavaScript.
- Prints a whole page in one call, however long.
- Reads compressed replies. Scry asks for none, and fails if a server sends gzip anyway.
- Reads non-UTF-8 pages. Scry garbled the accented letters of an ISO-8859-1 test page.
- Prints Markdown, or a list of every link on the page.
- Per its help: evaluates your JavaScript (`--eval`), takes a CSS `--selector`, dumps HTML, the raw body, page assets or cookies, fetches in batches, runs as a CDP or MCP server, and supports proxies and cookie storage.

**Only Scry:**

- Bounds each call, to 4,000 characters of text by default and 20,000 with `--max`, reads on with `--from`, and jumps to a phrase with `--find`. `obscura fetch` lists no length limit, offset or search.
- Numbers links in the text and prints their addresses only when asked.
- Fences page text with a random mark that says it is untrusted.

Both refuse private and loopback addresses unless told otherwise.

## Limits of these measurements

- One machine, one network, one day. Five runs a real page is few, and remote servers and caches vary.
- Only cold starts. Obscura's server and MCP modes keep a process running and were not measured.
- The local pages are simple, generated and have no scripts or external files.
- The text check looks for one or two sentences. It does not show that the rest is complete or correct.
- Bytes are not tokens, and no agent task was run, so this says nothing about tokens per task or task success.
- One Obscura build (no rendering, no stealth) with default settings. Other builds or settings may differ.
- The tools send different request headers (Scry speaks HTTP/1.0), so a server may answer them differently.

## Run it yourself

You need Linux, Python 3.9 or newer and GNU time. The real-page part loads each site up to 10 times per tool.

In a new, empty folder:

```sh
base=https://github.com/h4ckf0r0day/obscura/releases/download/v0.2.9
curl -fsSLO "$base/obscura-x86_64-linux-no-render.tar.gz"
curl -fsSLO "$base/SHA256SUMS"
sha256sum -c --ignore-missing SHA256SUMS
mkdir obscura && tar -xzf obscura-x86_64-linux-no-render.tar.gz -C obscura

SCRY=/path/to/scry OBSCURA=$PWD/obscura/obscura /path/to/this/repo/bench/run.sh
```

Add `local` or `real` to run one part. Run as root, the script drops to uid 65534, so that user must be able to read and run both binaries.
