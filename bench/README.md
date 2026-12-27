# Scry and Obscura, measured

Scry 0.1.0 against [Obscura](https://github.com/h4ckf0r0day/obscura) v0.2.9 on one job: fetch a page and print its text. Measured on 2026-12-27.

## In short

- **Memory:** Scry peaked at 2.0 to 5.0 MiB, Obscura at 28 to 66 MiB.
- **Time, local static pages:** Scry took 3.4 to 11.4 ms a call, Obscura 12 to 34 ms.
- **Time, real pages:** Scry was faster on Wikipedia, the Python docs and rust-lang.org, about the same on Hacker News, and **slower on example.com**.
- **JavaScript:** Scry **could not read** the page whose text is made by a script. Obscura could.
- **Whole long pages:** Scry **loses badly**. Our 879 KB page took Scry 172 calls and 2.0 s, and Obscura one call and 34 ms.
- **Output size:** one Scry call prints less because it stops at 4,000 characters. Its text is not tighter: over a whole static page it was usually longer than Obscura's.

## What ran

| | Scry | Obscura |
|---|---|---|
| Version | 0.1.0, the release binary (built from a clean clone), SHA-256 `3e21a09a037c3747…` | v0.2.9 (`96b4956`), `obscura-x86_64-linux-no-render.tar.gz`, checked against the release's `SHA256SUMS` |
| Command | `scry URL` | `obscura fetch --dump text --quiet URL` |
| Loopback | `--allow-private` | `--allow-private-network` |
| Program size | 3.1 MB (1.2 MB gzipped) | 60.8 MB; the download is 44.1 MB and also holds a 58.1 MB `obscura-worker`, which `fetch` ran without |

Obscura ran with its defaults (`--wait-until load`, no `--wait`).

Machine: x86-64 Linux, 32 logical CPUs, not reserved for benchmarking.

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
| 1.2 KB | 3.4 (1.9 to 5.2) | 12.4 (10.5 to 19.5) | 2.0 | 28.0 | 896 B | 722 B |
| 43 KB | 3.6 (2.5 to 7.8) | 12.6 (10.9 to 15.5) | 2.2 | 28.5 | 4,164 B, cut | 32,124 B |
| 879 KB | 11.4 (10.0 to 13.4) | 33.7 (31.4 to 38.5) | 5.0 | 38.1 | 4,164 B, cut | 665,195 B |

Every time includes starting a process from the test harness, about 1.3 ms (measured with `/bin/true`). A second run of the local pages gave Scry 2.7, 3.6 and 11.5 ms, and Obscura 11.7, 13.0 and 34.1 ms.

**Reading the whole page** (Scry pages through with `--from`, downloading the page again on each call):

| HTML size | Scry | Obscura |
|---|---|---|
| 1.2 KB | 1 call, 4 ms, 896 B | 1 call, 12 ms, 722 B |
| 43 KB | 9 calls, 27 ms, 34,254 B | 1 call, 13 ms, 32,124 B |
| 879 KB | 172 calls, 1,996 ms, 712,594 B | 1 call, 34 ms, 665,195 B |

For an agent, each of those calls is also a tool call.

## Real pages

| Page | Scry ms | Obscura ms | Scry MiB | Obscura MiB | Scry, one call | Obscura | Sentences found, Scry | Obscura |
|---|---|---|---|---|---|---|---|---|
| [example.com](https://example.com/) | 120 (111 to 122) | **83** (78 to 85) | 3.2 | 28.8 | 282 B | 1,302 B | 1 of 1 | 1 of 1 |
| [Wikipedia: Web browser](https://en.wikipedia.org/wiki/Web_browser) | **659** (626 to 752) | 1,443 (1,419 to 1,626) | 4.2 | 65.5 | 4,778 B, cut | 28,532 B | 1 of 1 | 1 of 1 |
| [Hacker News](https://news.ycombinator.com/) | 1,243 (1,214 to 1,370) | 1,368 (1,173 to 1,657) | 3.5 | 36.3 | 4,185 B, cut | 4,236 B | 1 of 1, in the second call | 1 of 1 |
| [Python docs: json](https://docs.python.org/3/library/json.html) | **81** (81 to 83) | 1,200 (1,058 to 1,230) | 3.5 | 47.3 | 4,214 B, cut | 27,782 B | 1 of 1 | 1 of 1 |
| [rust-lang.org](https://www.rust-lang.org/) | **118** (114 to 348) | 176 (175 to 473) | 3.2 | 46.0 | 3,867 B | 2,704 B | 2 of 2 | **1 of 2** |
| [quotes.toscrape.com/js](https://quotes.toscrape.com/js/) | 1,169 (1,168 to 1,172) | 1,994 (1,990 to 2,401) | 3.2 | 36.8 | 232 B | 1,499 B | **0 of 1** | 1 of 1 |

The last page is a practice site for scrapers, chosen because a script writes its content. Scry's shorter time there does not count: it did not get the content.

With link addresses (one extra run each):

| Page | `scry --links`, first call | `obscura fetch --dump markdown`, whole page |
|---|---|---|
| example.com | 282 B | 1,344 B |
| Wikipedia | 8,713 B | 102,283 B |
| Hacker News | 8,215 B | 9,843 B |
| Python docs | 6,191 B | 38,325 B |
| rust-lang.org | 5,380 B | 7,248 B |
| quotes.toscrape.com/js | 408 B | 1,796 B |

### Behind the numbers

- **Whole text of a page, in characters, Scry then Obscura:** Wikipedia 35,891 and 28,170; Python docs 27,674 and 27,502; Hacker News 4,946 and 4,198; rust-lang.org 3,616 and 2,694 (without its headline, see below); example.com 171 and 918; the script-made page 106 and 1,458.
- **Obscura's text output leaves out `title`, `header`, `nav`, `aside` and `footer` elements** (seen on a test page). That removes clutter. On rust-lang.org it also removed the headline, which sits in a `header`.
- **Scry keeps that clutter and counts it against its 4,000 characters.** On Wikipedia, about 3,500 characters of the first call were menus and the language list before the article began. Obscura reached the same sentence after about 260.
- example.com runs a script that adds the sentence in other languages, so Obscura printed more. Scry was slower there; we did not find out why.
- Obscura also fetches a page's stylesheets and scripts (seen on a test page) and runs the scripts. Scry makes one request, plus redirects. We did not break down where either tool's time goes.

## What one can do and the other cannot

Compared with `obscura fetch`. What is marked "per its help" was not tried.

**Only Obscura:**

- Runs JavaScript.
- Prints a whole page in one call.
- Reads compressed replies. Scry asks for none, and fails if a server sends gzip anyway.
- Reads non-UTF-8 pages. Scry garbled the accented letters of an ISO-8859-1 test page.
- Prints Markdown, or a list of every link on the page.
- Per its help: evaluates your JavaScript (`--eval`), takes a CSS `--selector`, dumps HTML, the raw body, page assets or cookies, fetches in batches, runs as a CDP or MCP server, and supports proxies and cookie storage.

**Only Scry:**

- Bounds each call to about 4,000 characters of text and reads on with `--from`. `obscura fetch` lists no length limit or offset.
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
