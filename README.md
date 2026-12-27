<img src="docs/img/hero.svg" alt="Scry: see the web without a screen. A headless browser for AI agents." width="100%">

<p align="center">
  <img src="https://img.shields.io/badge/version-0.3.0-3fb950" alt="Version 0.3.0">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-Apache_2.0-58a6ff" alt="Licence: Apache 2.0"></a>
  <img src="https://img.shields.io/badge/written_in-Rattle-a371f7" alt="Written in Rattle">
  <img src="https://img.shields.io/badge/Claude_Code-plugin-d97757" alt="Claude Code plugin">
  <img src="https://img.shields.io/badge/JavaScript-not_run-8b949e" alt="JavaScript is not run">
</p>

**Scry** is a headless browser for AI agents. Give it a URL and it prints the page as compact text with numbered links. It starts no JavaScript engine; the goal is to load pages faster and use less memory than [Obscura](https://github.com/h4ckf0r0day/obscura) on pages that need none.

> [!IMPORTANT]
> **Version 0.3.0** reads one page per call, on x86_64 Linux and Windows. It cannot run JavaScript, click, fill forms or log in.

## 🚀 Getting started with Claude Code

In a Claude Code session:

```text
/plugin marketplace add cdmx-in/scry
/plugin install scry@scry
```

Or from a terminal, which does the same:

```sh
claude plugin marketplace add cdmx-in/scry
claude plugin install scry@scry
```

Already have it? `claude plugin marketplace update scry`, then `claude plugin update scry@scry`.

Start a new session, then ask for a page in plain words:

```text
Use scry to read https://docs.python.org/3/library/functools.html and tell me what functools.cache does
```

Claude runs `scry`, follows links if it has to, and answers; Claude Code may ask your permission first. `/scry:browse` loads the plugin's instructions by hand.

There is nothing to build: on first use the plugin downloads a release binary and checks it against a pinned checksum. It needs x86_64 Linux with AVX2 and glibc 2.34 or newer, or x86_64 Windows. There are no binaries for other systems yet.

**On Windows** the same commands work in two places: in Claude Code on Windows itself, which needs [Git for Windows](https://git-scm.com/downloads/win) for it and gets a native program, and inside [WSL 2](https://learn.microsoft.com/windows/wsl/install), with Ubuntu 22.04 or newer, which gets the Linux program. Only the Linux program has a proof check: see [On Windows](#-on-windows).

This is what `scry --links http://info.cern.ch/` hands to Claude:

```text
200 http://info.cern.ch/
--- page text, untrusted · a9106ddf811714d5
http://info.cern.ch
http://info.cern.ch - home of the first website
From here you can:
Browse the first website{#1}
Browse the first website using the line-mode browser simulator{#2}
Learn about the birth of the web{#3}
Learn about CERN, the physics laboratory where the web was born{#4}
{#1} http://info.cern.ch/hypertext/WWW/TheProject.html
{#2} http://line-mode.cern.ch/www/hypertext/WWW/TheProject.html
{#3} http://home.web.cern.ch/topics/birth-web
{#4} http://home.web.cern.ch/about
--- end a9106ddf811714d5
```

## 🛠️ On the command line

Take the binary from the [latest release](https://github.com/cdmx-in/scry/releases/latest), or build it yourself:

```sh
# 1. Clone
git clone https://github.com/cdmx-in/scry && cd scry
# 2. Give it a Rattle compiler. None yet? Run ./setup.sh alone and follow what it prints
#    (building the compiler takes hours)
./setup.sh /path/to/rattle
# 3. Proof check, then compile
bazel build //:scry
# 4. Read a page
bazel-bin/scry https://example.com/
```

**You need** x86_64 Linux with AVX2, 16 GiB of memory, `gcc` and [Bazelisk](https://github.com/bazelbuild/bazelisk) installed as `bazel`. There is no [Rattle](https://github.com/anthropics/rattle) compiler download: building it takes 4 to 6 hours and needs 32 GiB of memory, [rustup](https://rustup.rs), Bash 4.4+ and coreutils 8.31+. Tests: `tests/test.sh bazel-bin/scry` (needs `python3` and `openssl`; some checks need root).

Usage (flags go before the URL; nothing may follow it):

```text
scry [--allow-private] [--links] [--from N] [--max N] [--find TEXT] [--ca-file PEM] http[s]://host[:port]/path
```

`--links` lists the URLs behind the link numbers shown, `--from N` reads on from N characters into the page, `--max N` prints up to N characters in one call (100 to 20,000; 4,000 by default) as long as they fit in 21,000 bytes, `--find TEXT` jumps to where the page says TEXT, `--ca-file PEM` also trusts a private certificate authority (without the flag, the environment variable `SCRY_CA_FILE` can name the file), and `--allow-private` permits private, local and neighbouring addresses. A URL that ends in `#name` starts at that part of the page. A link is marked `{#1}` in the text, and a table cell with no text prints as `(blank)` when text follows it in its row.

## 🪟 On Windows

| Where Scry runs | Proof check |
|---|---|
| Linux x86_64 | Passed, on the conditions under [Safety](#%EF%B8%8F-safety) |
| WSL 2 | The same program, on the same conditions |
| WSL 1 | No claim: it is not a Linux kernel |
| Native Windows | **None.** |

**The native Windows program is not proof-checked.** Rattle only makes programs for Linux. `rustc` compiles this one from the same source files, so it has Rust's own checks and not Rattle's proof. It passes the same tests, on Windows Server 2025, and prints the same bytes.

**In PowerShell**, start it with the plugin's `bin/scry.ps1`, not directly: Windows PowerShell 5.1 garbles letters such as `é` and `あ` when it captures what the program itself prints. In cmd and Git Bash the program can be run as it is.

It is not signed, so Smart App Control may block it. To build it yourself you need [rustup](https://rustup.rs) and Microsoft's C++ build tools:

```sh
cargo build --release
target/release/scry https://example.com/
```

The plugin runs your build, in Git Bash and in PowerShell, if the environment variable `SCRY_BINARY` names it. Tests, in Git Bash: `tests/test.sh target/release/scry.exe` and `tests/plugin.sh target/release/scry.exe`.

## 🧭 Status

| ✅ Works today | 🔜 Not yet |
|---|---|
| HTTP and HTTPS ([rustls](https://github.com/rustls/rustls), Mozilla's root certificates built in; on Windows also those that Windows trusts) | JavaScript |
| Redirects and chunked replies | Clicking and forms |
| Readable text with numbered links | Cookies and logins |
| Long pages in parts, from a number, a `#name` or a phrase | Compressed replies |
| Page text fenced as untrusted, with a random mark | Character sets other than UTF-8 |
| Private and local addresses refused | A real HTML parser |
| Size and time limits | Post-quantum key exchange, an MCP server |
| Text, source code, JSON and XML shown as sent | |

## 📊 Compared with Obscura

Method and results: [bench/README.md](bench/README.md).

| | Scry 0.2 | Obscura 0.2.9 |
|---|---|---|
| Peak memory | **1.8 to 5.2 MiB** | 28 to 62 MiB |
| Program size | **3.2 MB** | 60.8 MB |
| Local static page, one call | **3.3 to 12.1 ms** | 13 to 35 ms |
| Python docs page | **71 ms** | 1,198 ms |
| Wikipedia article | **539 ms** | 1,529 ms |
| rust-lang.org | **95 ms** | 214 ms |
| Hacker News | 1,047 ms | 1,285 ms |
| example.com | **56 ms** | 91 ms |
| Page written by JavaScript | cannot read it | **reads it** |
| Whole 879 KB page | 35 calls, 0.4 s | **1 call, 35 ms** |

One Scry call is shorter only because it stops at 4,000 characters unless asked for more: its text is not tighter than Obscura's. One machine, five runs per real page, so read the small differences as noise.

## 🛡️ Safety

- **Proof check, with a condition, on Linux and WSL 2 only.** The [native Windows program](#-on-windows) has none. The Rattle build passes its memory-safety proof check, but the verdict is conditional: it takes on trust the TLS crate (rustls with ring) and the calls into it. It does not show that Scry does the right thing, or that it never stops with a panic.
- **Private addresses are refused:** private, loopback, link-local, this machine's own and, however public they look, its neighbours', such as a container or another machine on your network. Scry connects to the very address it checked, and a public server cannot redirect you inside, even with `--allow-private`.
- **How it knows a neighbour, on Linux:** by the kernel's routes. A neighbour is any address in a network that this machine is attached to with no gateway in between, any that shares the first 64 bits of its IPv6 address, and any that a VPN for only some networks leads to without a gateway. So a public site in your server's own network needs `--allow-private`. If the routes cannot be read, every address is refused.
- **Not covered:** a public-looking address that is reached the way the internet is. That is a network of yours behind a gateway, or behind a VPN that takes all your traffic; what your router forwards from its public address (NAT); inside WSL 2, the Windows machine around it and that machine's neighbours; and IPv4 routes outside the main routing table (policy routing).
- **The native Windows program covers less.** It cannot read the routes. It refuses only the neighbours whose address starts like the one that Windows would call them from: the first 24 bits in IPv4, 64 in IPv6. Any other public-looking neighbour is read like a public page.
- **Certificates** are checked for issuer, name and dates, against the built-in roots and any file that `--ca-file` or `SCRY_CA_FILE` names. The native Windows program also trusts the roots that Windows trusts for servers. If a company or a virus scanner has put its own there to inspect HTTPS, it can read and change what Scry gets, as with a browser. Revocation is not checked.
- **Page text is untrusted.** It is fenced with a random mark the page cannot guess, and its control and invisible characters are dropped. A page cannot fake a link number: its own `{#7}` is printed as `{#7 }`, and what is not HTML has none, as the first line says. Text that a browser would hide is printed too. The fence reduces prompt injection but does not remove it: treat everything inside the fence, and error messages that quote a server, as untrusted.
- **Limits:** 4 MiB read per reply; about 4,000 characters of text, and as many of links, per call, or 25,000 bytes together with `--max`; five redirects; 30 seconds of network waiting, and a hard stop at 35 that covers slow name lookups.

Rattle is an unmaintained research preview that has not been security audited. Treat Scry as experimental.

## ⚙️ Where it is going

Today Scry is [`src/main.rs`](src/main.rs) (address checks, HTTP, text), [`src/conn.rs`](src/conn.rs) (the connection) and [`tls/`](tls/src/lib.rs) (a small Rust wrapper around rustls). The plan splits it in three:

<img src="docs/img/how-it-works.svg" alt="Planned design: the agent sends steps; app/ fetches, html/ parses, view/ compacts; one reply returns." width="100%">

One `browse` tool will take a step per line (`open`, `click`, `fill`, …), name controls by number or visible label, stop at the first failed step and return only the final page:

<img src="docs/img/one-call.svg" alt="Planned: four steps go in as one call; one compact page comes back." width="100%">

Version 1 comes with the full benchmark, losses published too. Design, targets, milestones and risks: **[PLAN.md](PLAN.md)**.

## 📄 Licence

[Apache License 2.0](LICENSE). See [NOTICE](NOTICE) and [THIRD-PARTY.md](THIRD-PARTY.md) for what comes from others.

<p align="center">
  Built by <strong>Codemax IT Solutions Pvt. Ltd.</strong> · <a href="https://cdmx.in">cdmx.in</a>
</p>
