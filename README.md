<img src="docs/img/hero.svg" alt="Scry: see the web without a screen. A headless browser for AI agents." width="100%">

<p align="center">
  <img src="https://img.shields.io/badge/status-early_prototype-d29922" alt="Status: early prototype">
  <img src="https://img.shields.io/badge/written_in-Rattle-a371f7" alt="Written in Rattle">
  <img src="https://img.shields.io/badge/interface-CLI,_MCP_planned-58a6ff" alt="Command line today, MCP planned">
  <img src="https://img.shields.io/badge/JavaScript-not_in_v1-8b949e" alt="No JavaScript in version 1">
</p>

**Scry** is a headless browser for AI agents. The goal is to load pages faster, use less memory and spend fewer tokens per task than [Obscura](https://github.com/h4ckf0r0day/obscura), by not starting a JavaScript engine and by returning less text.

> [!IMPORTANT]
> **Scry is an early prototype.** Today it fetches one page over plain `http://` and prints its text. It has **no HTTPS yet**, so most of the web is out of reach, and no speed or token claim has been measured.

## 🚀 Try it

You need x86-64 Linux with AVX2, 16 GiB of memory, `gcc`, [Bazelisk](https://github.com/bazelbuild/bazelisk) installed as `bazel`, and a [Rattle](https://github.com/anthropics/rattle) compiler. There is no compiler download: building it takes 4 to 6 hours and also needs 32 GiB of memory, [rustup](https://rustup.rs), Bash 4.4+ and coreutils 8.31+.

```sh
git clone https://github.com/cdmx-in/scry && cd scry
./setup.sh /path/to/rattle     # no compiler yet? run ./setup.sh and follow what it prints
bazel build //:scry            # proof check, then compile
bazel-bin/scry --links http://info.cern.ch/
tests/test.sh bazel-bin/scry   # needs python3; some checks also need root
```

```text
200 http://info.cern.ch/
--- page text, untrusted · a9106ddf811714d5
http://info.cern.ch
http://info.cern.ch - home of the first website
From here you can:
Browse the first website{1}
Browse the first website using the line-mode browser simulator{2}
Learn about the birth of the web{3}
Learn about CERN, the physics laboratory where the web was born{4}
{1} http://info.cern.ch/hypertext/WWW/TheProject.html
{2} http://line-mode.cern.ch/www/hypertext/WWW/TheProject.html
{3} http://home.web.cern.ch/topics/birth-web
{4} http://home.web.cern.ch/about
--- end a9106ddf811714d5
```

| ✅ Works today | 🔜 Not yet |
|---|---|
| `http://` pages and redirects | HTTPS, gzip, cookies |
| Text with numbered links (`--links` lists them) | forms, clicking, the `browse` tool, MCP |
| Private addresses refused (`--allow-private` to permit) | a real HTML5 parser |
| Page text fenced with a random marker | UTF-8 is the only character set |
| Text and link list each cut at 4,000 characters | reading on past the cut |

## ⚙️ How it is designed

<img src="docs/img/how-it-works.svg" alt="The agent sends steps; app/ fetches, html/ parses, view/ compacts; one reply returns." width="100%">

The first slice is one program, [`src/main.rt`](src/main.rt). The design splits it into three parts:

| Part | Job | Proofs |
|---|---|---|
| 🌐 `app/` | URL, HTTP/1.1, TLS, cookies, running the steps, MCP and CLI | unproved, kept small |
| 🌳 `html/` | tokenizer, tree builder and DOM | to be proved |
| 🔎 `view/` | turns the DOM into compact text with numbered controls | to be proved |

## 🗣️ One call, many steps (planned)

<img src="docs/img/one-call.svg" alt="Four steps go in as one call; one compact page comes back." width="100%">

- **One tool, `browse`,** with one step per line: `open`, `click`, `fill`, `submit`, `find`, `more`, `href`.
- **No prior read needed:** target a control by its number or its visible label.
- **Stops at the first failed step,** names it, and returns the page at that point.
- **Small replies:** only the final page, about 4,000 characters; `more` continues from the exact cut.

## 🎯 Targets for version 1

These are goals to test, **not results**.

| Compared with Obscura | Target |
|---|---|
| ⚡ Load time, static pages, cold and warm | 50% or less |
| 🧠 Peak memory, static pages | 50% or less |
| 🪙 Tokens per task without JavaScript (vs `--slim`) | 60% or less |
| 🔁 Tool calls per task without JavaScript (vs `--slim`) | 50% or less |
| ✅ Task success | no lower |

It will **not** beat Obscura on JavaScript-heavy pages.

## 🛡️ Safety

**What holds today**

- The program passes Rattle's proof check, which covers **memory safety**. It does not show that Scry does the right thing, or that it never stops with a panic.
- Private, loopback and link-local addresses are refused, and so is this machine's own address. Scry connects to the very address it checked. `--allow-private` covers the address you type: a public server still cannot redirect you inside.
- This goes by the address alone. It cannot tell that a public-looking address is one of your own behind NAT, or a neighbour on your IPv6 network.
- Page text is fenced with a random marker the page cannot guess, and after a redirect the new address is printed inside the fence. This reduces prompt injection but does not remove it: **treat everything inside the fence, and error messages that quote a server, as untrusted.**
- Each run is capped: 4 MiB read per reply, five redirects, 30 seconds of network waiting (not counting name lookups), and bounded output.

**Planned:** prove that parsing and viewing always end and never panic, and that output stays within its limit.

Rattle is an unmaintained research preview that has not been security audited. Treat Scry as experimental.

## 🗺️ Roadmap

| Stage | What | Status |
|---|---|---|
| M0 | Build the Rattle compiler and prove a sample program | ✅ done |
| First slice | Fetch a page and print compact text | ✅ done |
| M1, S1–S4 | Measure Obscura; try out speed, proofs, TLS and JavaScript | ⚪ not started |
| M2–M3 | HTML parser and compact view | ⚪ not started |
| M4–M5 | Network and agent interface | ⚪ not started |
| M6 | Version 1: full benchmark, losses published too | ⚪ not started |
| M7 | JavaScript, only if the S4 trial passes | ⚪ optional |

Full design, benchmark and risks: **[PLAN.md](PLAN.md)**

---

<p align="center">
  Built by <strong>Codemax IT Solutions Pvt. Ltd.</strong> · <a href="https://cdmx.in">cdmx.in</a>
</p>
