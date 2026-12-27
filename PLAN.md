# Plan: Scry, an agent-first headless browser in Rattle

**Verdict:** go, but in stages.
- Beating Obscura is realistic for cold and warm loads of static or server-rendered pages, for memory, and for tokens and tool calls.
- It is not realistic on JS-heavy pages.
- The language is not the lever. The gain comes from not starting V8 and from returning less text.

"Inferred" marks what was not read or measured. This plan was written before any code; since then the compiler has been built and a first slice written (see the README).

Paths: `R/` = [anthropics/rattle](https://github.com/anthropics/rattle) at `3237c14`, `O/` = [h4ckf0r0day/obscura](https://github.com/h4ckf0r0day/obscura) at `508d54e`.

## Limits of the idea

1. **Building Rattle needs a large machine.** See [Build requirements](#build-requirements).
   - There is no prebuilt compiler release.
2. **Real sites hide the gain.** Network and TLS time is the same for both.
3. **Heavy SPAs need a JIT.** QuickJS will lose to V8 there.
4. **Without proofs, "even safe code can corrupt memory"** (`R/rattle/README.md`). An unproved Rattle parser is less safe than Obscura's Rust.

## Build requirements

| Needed | To bootstrap the compiler | To use it |
|---|---|---|
| CPU | x86-64 Linux with AVX2; 4–6 h on 12 cores | x86-64 Linux with AVX2 |
| Memory | 32 GiB | 16 GiB |
| Disk | about 10 GB (100 GB for Rattle's full tests) | about 10 GB |
| Tools | gcc, Bash 4.4+, coreutils 8.31+, rustup `nightly-2026-08-15` with the musl target, Bazelisk (Bazel 9.3.1) | gcc, Bazelisk |

The figures are Rattle's (`R/rattle/README.md`). The benchmark serves pages on loopback, which Scry refuses by default, so it needs `--allow-private`.

## Findings

**1. Library**
- *Present:*
  - blocking TCP/UDP with timeouts, and DNS (`R/rattle/library/std/src/net/`, `R/rattle/library/third_party/rust/std/src/net/tcp.rt`)
  - raw epoll, landlock and getrandom wrappers (`std/src/os/linux.rt`)
  - threads, locks, async syntax, hash and B-tree maps, UTF-8, arenas (`library/arena`), `Simd`, and vectorised `find_byte` (`core/src/slice/words.rt`)
- *Missing:*
  - TLS, HTTP, URL, HTML, a JSON parser and any JS engine
  - an async runtime (I found only a test executor)
  - `mmap`, `io_uring` and process spawning (`R/rattle/docs/GUIDE.md`, "What is missing")
- *Reusable:* the verified inflate in `R/rattle/examples/zlib`. I found no gzip or CRC-32 there. Its codec target is visible only inside that folder, so copy the crate.

**2. Foreign code** (`R/rattle/compiler/backend/abi/ffi/README.md`)
- C links through `cc_deps`, and Rust through `rust_deps`. The image may be static or dynamic, and it brings in libc and Rust's std.
- Foreign contracts become axioms. The verdict then covers MIR only, not the executable.
- **QuickJS:** plausible. Its host functions call back into Rattle, which forces `proved = False`.
- **TLS:** use rustls through `rust_deps`. Obscura also uses rustls (`O/Cargo.toml`), so the comparison is fair.
- **V8:** perhaps linkable, but I found no C++ test, and it brings back the startup cost we want to remove. Reject it.
- `rattle build --unproved` works. The Rust dialect still checks indexes and overflow at run time (`R/rattle/tests/dialect/README.md`), so write unproved code in it. A panic kills the process, with no unwinding (GUIDE).

**3. Obscura's time**

| Cost | Evidence | Removable? |
|---|---|---|
| New V8 runtime from the snapshot on every navigation, even static pages | `init_js` in `O/crates/obscura-browser/src/page.rs:2384`, called unconditionally in `navigate_single`; `O/crates/obscura-js/src/runtime.rs:789` | Yes |
| Bootstrap parsing | Already in the snapshot (`O/crates/obscura-js/build.rs`) | Little left |
| Small scripts on static pages; Markdown conversion in JS | `page.rs` `navigate_single`; `O/crates/obscura-cli/src/main.rs:2204` | Yes |
| 150 ms quiet window, only if the event loop is still busy | `page.rs` `settle`; `runtime.rs:4441` | Partly |
| 500 ms quiet window, only for `networkidle` | `page.rs:4937` | By not offering it |
| Image/font warm-up, up to 1 s twice, render builds only | `page.rs` `navigate_single` | Avoid by using the no-render build |
| Page JS, network, TLS | – | No |

An idle static page has no fixed wait. Obscura's benchmark repo reports about 44 ms median per cold stage, Preact 45 ms and React 81 ms. So I infer that most of the 51 ms that Obscura's README reports for static HTML is process plus V8 startup. S1 must measure this.

**4. Obscura's agent interface** (`O/crates/obscura-mcp/src/lib.rs`)
- **Schemas:** 36 tools, about 11,900 characters minified. `--slim` lists 8 tools, about 2,700 characters. (I counted these from source, no-render, without web search.) Slim is already small, so our savings must come mostly from results and round trips.
- **Extra calls:** `browser_navigate` returns only URL and title, so reading needs a second call. Click and fill return only an acknowledgement. `browser_fill_form` is the only batching.
- **Controls crowd out text:** `browser_snapshot` spends its 4,000 characters on controls first, then body text. Link labels can appear twice.
- **No continuation:** `truncate` reports how much is left but takes no offset. Reading on means resending the start with a larger `max_chars`.
- **Verbose:** forms and extraction use pretty-printed JSON. Each new snapshot invalidates old refs (`O/docs/Use-the-MCP-server.md`).
- **Slow refs:** `rebuild_interactive_refs` runs one whole-document selector query per control.
- **No delimiter:** page text and titles are not marked as untrusted.

## Recommended design

Use a separate repo that points at Rattle with `local_path_override`, as `R/rattle/tests/outside/MODULE.bazel` does.

- `html/`: tokenizer, tree builder and arena DOM (`Vec<Node>`, `u32` links, text as spans of the body). Proved.
- `view/`: DOM to compact text with inline refs. Proved.
- `app/`: URL, HTTP/1.1, cookies, rustls shim, step runner, MCP over stdio, and CLI. Dialect code, unproved, kept small.

**v1 scope:** GET/POST, redirects, gzip, cookies, UTF-8 and Windows-1252, links, forms, compact text.

**Left out of v1:** JavaScript (since added: see below), CDP, CSS and layout, screenshots, PDF, HTTP/2, brotli, tabs, proxies, stealth.
- CDP is not needed. Puppeteer/Playwright compatibility adds round trips and serves neither goal.
- When a page has scripts and almost no text, output says `js: not run`, so an empty SPA never looks like success.

**One tool, `browse(do, max?)`,** with one step per line:

```
open https://site/login
fill "Email" "a@b.c"
click "Sign in"
```

- **Steps:** `open`, `click`, `fill`, `submit`, `find`, `more`, `href`. Targets are a ref or a visible label, so known flows need no prior read.
- **Batching:** it stops at the first failed step, names it, and returns the page at that point.
- **Output:** only the final page, about 4,000 characters by default, with controls inline (`Docs{#12}`) and URLs omitted unless asked with `href`. A cursor continues from the exact cut.
- **Trust boundary:** one metadata line written by us, then page content, including title and page-supplied URLs, between delimiters with a per-reply random nonce. Ref-like text in the page is escaped. This reduces prompt injection but does not eliminate it.
- **CLI:** the same steps and output, so a shell agent pays no tool schema.

**Untrusted input**
- Cap body size, node count, nesting depth, header size and redirects.
- Block private addresses by default. Check the resolved IP and connect to that same IP, on every redirect (Obscura's equivalent is `O/crates/obscura-ssrf`).
- Run as an unprivileged user in a container. Rattle's own README says it is not security audited, so call this experimental.

## What to prove

1. **First:** no undefined behaviour in `html/` and `view/`.
2. **Next:** they always end and never panic, because a panic kills the session.
3. **Then:** output never exceeds the cap, and page text cannot produce the closing delimiter.
4. **Not proved:** HTML5 conformance (use html5lib tests), HTTP, TLS, QuickJS, speed.

A proved crate cannot depend on an unproved one, and a library's proof counts only through a program's verdict. So add `check/`, a small foreign-code-free program over stdin that uses both crates and gets the full verdict. The shipped browser uses the same source but has **no verdict of its own**.

## Benchmark

- **Baseline:** Obscura v0.2.9 (`96b4956`), asset `obscura-x86_64-linux-no-render.tar.gz`, checked against `SHA256SUMS`. The clone is a later commit (`508d54e`), so recheck cited behaviour at the tag.
- **Never pass `--wait`:** an explicit value is a fixed sleep (`O/crates/obscura-cli/src/main.rs`, `Fetch`). The benchmark repo's `head-to-head.py` passes it, so don't reuse that script.
- **Pages:** a local server with a fixed corpus: small static, 100 KB article, 1 MB table, 2,000 links, malformed HTML, login form. Add the obstacle-course fixtures at `2d7bc30`, with JS pages reported separately, including failures.
- **Speed:** cold process and warm session, alternating order, pinned cores, at least 30 runs, median and p95. Pages/s at 1, 4 and 8 workers. Peak RSS from GNU `time -v`.
- **Correctness:** normalised text, link set and form fields must match Obscura and a checked-in expected file. A mismatch voids the timing.
- **Agent tasks:** about 12 fixed tasks (find a fact, read past the cut, follow links, log in, submit a form, plus JS tasks). Same model and prompt, at least 5 runs each. Report tokens (schemas, arguments and results, one tokenizer for all), tool calls and success. Compare with Obscura's default **and** `--slim` modes.

## Milestones

Thresholds are my proposed gates. Spikes are throwaway code.

| # | Create | Reuse | Test / proof | Exit; otherwise fallback |
|---|---|---|---|---|
| M0 Environment | `MODULE.bazel`, `setup.sh` | `R/rattle/bootstrap.sh`, `tests/outside` | `tests/programs/cat` proves and runs | Compiler works and is archived. Else stop. |
| M1 Baseline | `bench/run.py`, `pages/`, `tasks.json`, `expected/` | Obstacle course | Repeat runs agree within 5% | Obscura's startup share measured. If under 30% of static time, drop the speed claim and keep the token goal. |
| S1 Speed spike | `spike/get.rt` | `std::net`, `find_byte` | Fetch from loopback, scan tags, print | Cold ≤25% of Obscura, both with and without a linked libc image. Else profile once, then stop. |
| S2 Proof spike | `spike/tok/` | `R/rattle/examples/exprc`, `skills/rattle` | Tokenizer subset: safe, ends, never panics | Verdict passes and stays within 2x of the unproved build's speed. Else prove safety only. If that fails too, reconsider Rattle. |
| S3 TLS spike | `spike/tls/` | `R/rattle/tests/ffi/rust` | Good certificate works; expired and wrong-host fail | HTTPS works with a set `foreign_stack`. Else a C TLS library; else HTTP only. |
| S4 JS spike | `spike/qjs/` | `R/rattle/tests/ffi/callbacks` | Run the React and Preact bundles; interrupt and memory limits fire | Engine start plus bundle time leaves room to beat 81/45 ms. Else no JS: send those pages to Obscura. |
| M2 HTML | `html/`, `check/` | `library/arena`, S2 | html5lib tests, fuzzing; safety, then ending and no panics | ≥95% of in-scope tests, no crashes, `check` gets a verdict |
| M3 View | `view/` | M2 | Expected outputs; cap and delimiter proofs | Matches corpus. Cutting then `more` loses and repeats nothing. |
| M4 Network | `app/{url,http,cookie,tls}.rt` | S3, copied zlib inflate | Bad chunking, gzip bombs, redirect to private IP | All hostile cases refused; corpus loads |
| M5 Agent interface | `app/{json,steps,mcp,main}.rt` | M3, M4 | Batch stops on failure; forged refs and delimiters fail; stale refs refused | One tool, schema ≤800 characters; login in one call |
| M6 v1 gate | `README.md`, results | M1 | Full benchmark | On static pages: cold and warm ≤50% of Obscura's time, RSS ≤50%, higher throughput. On no-JS tasks: tokens ≤60% of `--slim`, calls ≤50%, success no lower. Publish the losses too. |
| M7 JS, only if S4 passes | `js/` | QuickJS, obstacle course | Obstacle fixtures, watchdog tests | Matching output and faster on React, Preact and Vue. Start the engine only on pages with scripts. |

After M0, run the baseline and spikes first. S4 comes early because it decides whether this can become a full browser, but it does not block v1.

## Top risks

1. **Toolchain:** unmaintained, with known front-end miscompilations (`R/rattle/docs/THREAT_MODEL.md`). Pin `3237c14`.
2. **Proof effort:** large functions can exceed the prover's step limit (GUIDE). Keep tokenizer states as small functions.
3. **DOM API size (M7):** Obscura's `bootstrap.js` is 22,297 lines. A subset for three frameworks is still the largest piece of work.
4. **Linked libc and Rust std:** may eat part of the startup gain. S1 measures this.
5. **Narrow win:** many modern pages need JS, so v1 suits docs, articles and server-rendered sites.

## Trade-offs still open

- v1 was to have no JavaScript. `--js` has since come early, by another way than M7: QuickJS-ng over linkedom, in a jailed process with no network, for one page per call and only when asked. If JavaScript turns out to be mandatory, S4 decides the whole project.
- JavaScript-heavy pages could be handed off to Obscura.
- If only speed and tokens mattered, adding this interface and a no-V8 path to Obscura would be far less work than building in Rattle.

**Skipped / unchecked:** no timings taken, token savings are targets, and QuickJS and rustls linking are inferred from the FFI docs and tests.
