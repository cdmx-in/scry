//! Runs a page's scripts: QuickJS, over linkedom, in a process of its own. That process jails itself
//! before it reads the page. From then on it has no network, no files and no other processes, and
//! nothing but its two pipes. It asks for each URL over them, and Scry decides and fetches (`src/js.rs`).
//!
//! Scry's side is plain calls with no callbacks: a Rattle program that foreign code calls back into
//! gets no proof verdict. The engine's side is taken over in the worst case, so Scry's side believes
//! nothing it says.

use std::cell::Cell;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::context::EvalOptions;
use rquickjs::{Array, Context, Ctx, Exception, Function, Module, Object, Runtime, Value};

const BUNDLE: &str = include_str!("../dom/bundle.js");
const MAX_URL: usize = 2048;
/// More than Scry reads of a reply, even if every byte of it became a U+FFFD.
const MAX_BODY: usize = 16 << 20;
const MAX_DOM: usize = 8 << 20;
/// How long past its own limit a worker may live before it is killed. It needs some of it to write out
/// what there is of the page.
const GRACE_MS: u64 = 4500;
/// What scripts may use of memory.
const MEMORY: u64 = 512 << 20;
/// How a worker ends that could not jail itself, and so has not read the page.
const NO_JAIL: i32 = 4;
/// The page's scripts were still at work when their time was up: the last bit of what `missed` gives,
/// after those that `dom/shim.js` sets.
const LATE: u32 = 1 << 6;

/// Whether a system call did what it was asked to.
fn check(result: i64) -> io::Result<()> {
    if result == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// One header line of the pipe protocol, bounded whatever the other side sends.
fn read_line(from: &mut impl BufRead) -> io::Result<String> {
    let mut line = Vec::new();
    from.take(8192).read_until(b'\n', &mut line)?;
    if line.is_empty() {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    if line.pop() != Some(b'\n') {
        return Err(bad("a line is too long"));
    }
    String::from_utf8(line).map_err(|_| bad("a line is not UTF-8"))
}

/// Whether `url` may be on a header line.
fn is_plain(url: &str) -> bool {
    url.len() <= MAX_URL && url.bytes().all(|b| b.is_ascii_graphic())
}

/// The words of a header line that are numbers.
fn numbers<const N: usize>(words: [&str; N]) -> io::Result<[usize; N]> {
    let mut out = [0; N];
    for (number, word) in out.iter_mut().zip(words) {
        *number = word.parse().map_err(|_| bad("not a number"))?;
    }
    Ok(out)
}

fn read_block(from: &mut impl Read, length: usize, most: usize) -> io::Result<String> {
    if length > most {
        return Err(bad("a block is too long"));
    }
    let mut block = vec![0; length];
    from.read_exact(&mut block)?;
    Ok(String::from_utf8_lossy(&block).into_owned())
}

// ---- Scry's side ---------------------------------------------------------------------------------

pub struct Js {
    child: Option<(Child, ChildStdin, BufReader<ChildStdout>)>,
    url: String,
    dom: String,
    goes: String,
    errors: u32,
    missed: u32,
    failure: &'static str,
}

/// Kills the worker if it is still alive after `millis`, so that no read or write here waits for
/// ever. A pidfd, so that the signal cannot reach another process that got the same number.
fn watch(pid: u32, millis: u64) -> io::Result<()> {
    // SAFETY: plain system calls; the descriptor is used by one thread and closed there.
    let pidfd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) } as i32;
    if pidfd < 0 {
        return Err(io::Error::last_os_error());
    }
    std::thread::spawn(move || {
        let mut ended = libc::pollfd { fd: pidfd, events: libc::POLLIN, revents: 0 };
        // SAFETY: as above.
        unsafe {
            if libc::poll(&mut ended, 1, millis.min(120_000) as i32) == 0 {
                libc::syscall(libc::SYS_pidfd_send_signal, pidfd, libc::SIGKILL, std::ptr::null::<libc::siginfo_t>(), 0);
            }
            libc::close(pidfd);
        }
    });
    Ok(())
}

fn spawn(url: &str, html: &str, millis: u64) -> io::Result<(Child, ChildStdin, BufReader<ChildStdout>)> {
    let mut child = Command::new("/proc/self/exe")
        .arg("--js-worker")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // What the page or its scripts write must not reach the caller outside Scry's fence.
        .stderr(if cfg!(debug_assertions) { Stdio::inherit() } else { Stdio::null() })
        .spawn()?;
    // Without these the worker reads an end instead of a page, and is gone.
    watch(child.id(), millis + GRACE_MS)?;
    let mut input = child.stdin.take().ok_or_else(|| bad("no pipe"))?;
    let output = BufReader::new(child.stdout.take().ok_or_else(|| bad("no pipe"))?);
    // One that could not jail itself is gone already. `next` finds that out, and why.
    let _ = input.write_all(format!("JOB {} {} {} {millis}\n{url}{html}", std::process::id(), url.len(), html.len()).as_bytes());
    Ok((child, input, output))
}

/// Starts the worker on the page at `url` whose text is `html`, to finish within `millis`.
pub fn start(url: &str, html: &str, millis: u64) -> Js {
    let child = spawn(url, html, millis).ok();
    Js { child, url: String::new(), dom: String::new(), goes: String::new(), errors: 0, missed: 0, failure: "not run, as no process for them could be started" }
}

/// Waits for the worker: 1 when it wants `url` with GET, 2 when it wants it with another method, 3 when
/// the page is ready, 4 when it is going to want the script at `url` and waits for no reply yet, and 0 when
/// it failed. Anything else that it says is a failure too.
pub fn next(js: &mut Js) -> u32 {
    let Some((child, _, output)) = &mut js.child else { return 0 };
    let mut step = || -> io::Result<u32> {
        let line = read_line(output)?;
        let words: Vec<&str> = line.split(' ').collect();
        match words[..] {
            ["F", method, url] if is_plain(url) => {
                js.url = url.to_string();
                Ok(if method == "GET" { 1 } else { 2 })
            }
            ["S", url] if is_plain(url) => {
                js.url = url.to_string();
                Ok(4)
            }
            ["D", errors, missed, goes, dom] => {
                let [errors, missed, goes, dom] = numbers([errors, missed, goes, dom])?;
                (js.errors, js.missed) = (errors as u32, missed as u32);
                js.goes = read_block(output, goes, MAX_URL)?;
                js.dom = read_block(output, dom, MAX_DOM)?;
                Ok(3)
            }
            _ => Err(bad("it sent something else")),
        }
    };
    step().unwrap_or_else(|e| {
        // Only one that has closed its pipe is about to end by itself.
        if e.kind() != io::ErrorKind::UnexpectedEof {
            let _ = child.kill();
        }
        let ended = child.wait().ok();
        js.failure = match ended.map(|status| (status.code(), std::os::unix::process::ExitStatusExt::signal(&status))) {
            Some((Some(NO_JAIL), _)) => "not run, as the jail for them could not be set up",
            Some((_, Some(libc::SIGKILL))) if e.kind() == io::ErrorKind::UnexpectedEof => "run, but they took too much time or memory",
            _ => "run, but the engine for them failed",
        };
        0
    })
}

pub fn url(js: &Js) -> &str {
    &js.url
}

/// The page as its scripts left it, as HTML.
pub fn dom(js: &Js) -> &str {
    &js.dom
}

/// Where a script wanted to take the reader instead, or nothing.
pub fn goes(js: &Js) -> &str {
    &js.goes
}

/// How many times a script failed.
pub fn errors(js: &Js) -> u32 {
    js.errors
}

/// What the page asked for that there is not here, one bit each.
pub fn missed(js: &Js) -> u32 {
    js.missed
}

/// What became of the scripts, when `next` gave 0.
pub fn failure(js: &Js) -> &str {
    js.failure
}

/// Answers the last request. A `status` of 0 is a refusal.
pub fn reply(js: &mut Js, status: u32, kind: &str, url: &str, body: &[u8]) -> bool {
    let Some((_, input, _)) = &mut js.child else { return false };
    let mut kind: String = kind.chars().filter(|c| c.is_ascii() && !c.is_control()).collect();
    kind.truncate(200);
    let head = format!("R {status} {} {} {}\n{kind}{url}", kind.len(), url.len(), body.len());
    input.write_all(head.as_bytes()).and_then(|()| input.write_all(body)).is_ok()
}

impl Drop for Js {
    fn drop(&mut self) {
        if let Some((child, _, _)) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

// ---- the jail -------------------------------------------------------------------------------------

/// Leaves the process able to use memory, its open pipes and a clock, and nothing else. Every other
/// system call fails with "operation not permitted", on all threads.
fn jail() -> io::Result<()> {
    if cfg!(not(target_arch = "x86_64")) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    const ALLOWED: &[libc::c_long] = &[
        libc::SYS_read, libc::SYS_write, libc::SYS_close, libc::SYS_fstat, libc::SYS_mmap, libc::SYS_mprotect,
        libc::SYS_munmap, libc::SYS_mremap, libc::SYS_brk, libc::SYS_exit, libc::SYS_exit_group,
        libc::SYS_rt_sigreturn, libc::SYS_rt_sigprocmask, libc::SYS_rt_sigaction, libc::SYS_sigaltstack,
        libc::SYS_futex, libc::SYS_clock_gettime, libc::SYS_gettimeofday, libc::SYS_getrandom,
        libc::SYS_sched_yield, libc::SYS_getpid, libc::SYS_gettid,
    ];
    let op = |code: u32, k: u32| libc::sock_filter { code: code as u16, jt: 0, jf: 0, k };
    let jump = |code: u32, k: u32, jt: u8, jf: u8| libc::sock_filter { code: code as u16, jt, jf, k };
    use libc::{BPF_ABS, BPF_JEQ, BPF_JMP, BPF_JSET, BPF_K, BPF_LD, BPF_RET, BPF_W};
    let load = BPF_LD | BPF_W | BPF_ABS;
    let is = BPF_JMP | BPF_JEQ | BPF_K;
    let deny = libc::SECCOMP_RET_ERRNO | libc::EPERM as u32;
    // AUDIT_ARCH_X86_64: a 32-bit call would have other numbers.
    let mut filter = vec![op(load, 4), jump(is, 0xc000_003e, 1, 0), op(BPF_RET | BPF_K, libc::SECCOMP_RET_KILL_PROCESS), op(load, 0)];
    // No new memory that can be run: QuickJS has no JIT.
    for call in [libc::SYS_mmap, libc::SYS_mprotect] {
        filter.extend([jump(is, call as u32, 0, 4), op(load, 16 + 2 * 8), jump(BPF_JMP | BPF_JSET | BPF_K, libc::PROT_EXEC as u32, 0, 1), op(BPF_RET | BPF_K, deny), op(load, 0)]);
    }
    // Only the advice the allocator uses: others act on the machine's memory when run by root.
    filter.extend([jump(is, libc::SYS_madvise as u32, 0, 4), op(load, 16 + 2 * 8), jump(is, libc::MADV_DONTNEED as u32, 0, 1), op(BPF_RET | BPF_K, libc::SECCOMP_RET_ALLOW), op(BPF_RET | BPF_K, deny)]);
    for &call in ALLOWED {
        filter.extend([jump(is, call as u32, 0, 1), op(BPF_RET | BPF_K, libc::SECCOMP_RET_ALLOW)]);
    }
    filter.push(op(BPF_RET | BPF_K, deny));
    let program = libc::sock_fprog { len: filter.len() as u16, filter: filter.as_mut_ptr() };
    // SAFETY: plain system calls, with a filter that lives until they return.
    unsafe {
        // Whatever the parent left open goes first, so that the pipes are all there is.
        check(libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32))?;
        for (what, most) in [(libc::RLIMIT_AS, 3u64 << 29), (libc::RLIMIT_CPU, 30), (libc::RLIMIT_CORE, 0), (libc::RLIMIT_FSIZE, 0)] {
            check(libc::setrlimit(what, &libc::rlimit { rlim_cur: most, rlim_max: most }) as i64)?;
        }
        check(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) as i64)?;
        check(libc::syscall(libc::SYS_seccomp, libc::SECCOMP_SET_MODE_FILTER, libc::SECCOMP_FILTER_FLAG_TSYNC, &program))
    }
}

/// Tries, from native code inside the jail, what someone who took over the engine would try, and says
/// what came of each.
fn probe() {
    let say = |what: &str, result: io::Result<()>| match result {
        Ok(()) => println!("{what}: ALLOWED"),
        Err(e) if e.raw_os_error() == Some(libc::EPERM) => println!("{what}: refused"),
        // The kernel looked at it, so the jail did not stop it.
        Err(e) => println!("{what}: NOT STOPPED ({e})"),
    };
    use std::net::{TcpListener, TcpStream, UdpSocket};
    say("connect over TCP", TcpStream::connect("127.0.0.1:9").map(drop));
    say("connect over TCP, IPv6", TcpStream::connect("[::1]:9").map(drop));
    say("listen", TcpListener::bind("127.0.0.1:0").map(drop));
    say("open a UDP socket", UdpSocket::bind("127.0.0.1:0").map(drop));
    say("open a Unix socket", std::os::unix::net::UnixDatagram::unbound().map(drop));
    say("read a file", std::fs::File::open("/proc/self/status").map(drop));
    say("write a file", std::fs::File::create("/tmp/scry-jail-test").map(drop));
    // SAFETY: each only asks the kernel, with arguments that do no harm where it says yes. Without the
    // jail none of them would give "operation not permitted".
    unsafe {
        let ask = |what: &str, result: i64| say(what, if result < 0 { Err(io::Error::last_os_error()) } else { Ok(()) });
        let none = std::ptr::null::<u8>();
        ask("open a netlink socket", libc::socket(libc::AF_NETLINK, libc::SOCK_RAW, 0) as i64);
        ask("run a program", libc::syscall(libc::SYS_execve, none, none, none));
        ask("run a program by its file", libc::syscall(libc::SYS_execveat, -1, none, none, none, 0));
        ask("start a process", libc::syscall(libc::SYS_clone, libc::CLONE_VM as i64 | libc::CLONE_THREAD as i64, 0, 0, 0, 0));
        ask("signal a process", libc::kill(libc::getpid(), 0) as i64);
        ask("trace a process", libc::ptrace(libc::PTRACE_PEEKUSER, 1, 0, 0));
        ask("read another process's memory", libc::syscall(libc::SYS_process_vm_readv, 1, 0, 0, 0, 0, 0));
        ask("open another process", libc::syscall(libc::SYS_pidfd_open, 1, 0));
        ask("make a namespace", libc::unshare(0) as i64);
        ask("use io_uring", libc::syscall(libc::SYS_io_uring_setup, 1, none));
        ask("change its limits", libc::syscall(libc::SYS_prlimit64, 0, libc::RLIMIT_CPU, none, none));
        ask("change its jail", libc::prctl(libc::PR_GET_SECCOMP) as i64);
        ask("make memory it can run", libc::mmap(std::ptr::null_mut(), 4096, libc::PROT_READ | libc::PROT_EXEC, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0) as i64);
        ask("make its memory runnable", libc::mprotect(std::ptr::null_mut(), 0, libc::PROT_EXEC) as i64);
        // At address 0, where there is no memory, so that nothing would come of it.
        ask("take memory from the machine", libc::madvise(std::ptr::null_mut(), 4096, libc::MADV_HWPOISON) as i64);
    }
}

// ---- the worker -----------------------------------------------------------------------------------

thread_local! {
    /// How many times a script has failed.
    static ERRORS: Cell<u32> = const { Cell::new(0) };
}

/// For whoever works on this: only a build with debug assertions prints it.
fn log(text: &str) {
    if cfg!(debug_assertions) {
        eprintln!("{}", &text[..text.floor_char_boundary(600)]);
    }
}

/// A script failed.
fn failed(text: &str) {
    ERRORS.set(ERRORS.get().saturating_add(1));
    log(text);
}

struct Fetched {
    status: u32,
    kind: String,
    url: String,
    body: String,
}

/// Tells Scry that the script at `url` will be asked for, so that it can fetch that by then.
fn announce(url: &str) {
    if is_plain(url) {
        // Without Scry there is nothing left to do. `ask` finds that out.
        let _ = writeln!(io::stdout(), "S {url}");
    }
}

/// Has Scry fetch `url`. A `status` of 0 is a refusal.
fn ask(method: &str, url: &str) -> Fetched {
    if !is_plain(url) || method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) {
        failed("not a URL that can be asked for");
        return Fetched { status: 0, kind: String::new(), url: String::new(), body: String::new() };
    }
    let exchange = || -> io::Result<Fetched> {
        let mut out = io::stdout().lock();
        writeln!(out, "F {method} {url}")?;
        out.flush()?;
        let mut input = io::stdin().lock();
        let line = read_line(&mut input)?;
        let words: Vec<&str> = line.split(' ').collect();
        let ["R", status, kind, address, body] = words[..] else { return Err(bad("not a reply")) };
        let [status, kind, address, body] = numbers([status, kind, address, body])?;
        let got = Fetched {
            status: status as u32,
            kind: read_block(&mut input, kind, MAX_URL)?,
            url: read_block(&mut input, address, MAX_URL)?,
            body: read_block(&mut input, body, MAX_BODY)?,
        };
        log(&format!("{method} {url}: {status} {}, {} bytes", got.kind, got.body.len()));
        Ok(got)
    };
    // Without Scry there is nothing left to do.
    exchange().unwrap_or_else(|_| std::process::exit(3))
}

struct Urls;

impl Resolver for Urls {
    fn resolve<'js>(&mut self, ctx: &Ctx<'js>, base: &str, name: &str, _: Option<ImportAttributes<'js>>) -> rquickjs::Result<String> {
        if let Ok(Some(mapped)) = ctx.globals().get::<_, Function>("__mapped").and_then(|map| map.call::<_, Option<String>>((name, base))) {
            return Ok(mapped);
        }
        let relative = name.starts_with('/') || name.starts_with('.') || name.contains("://");
        let base = url::Url::parse(base);
        match (relative, base.and_then(|base| base.join(name))) {
            (true, Ok(joined)) => Ok(joined.into()),
            _ => Err(Exception::throw_type(ctx, &format!("cannot resolve the module {name}"))),
        }
    }
}

struct Modules;

/// `text` as the inside of a JavaScript string.
fn quoted(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn is_script(kind: &str) -> bool {
    let kind = kind.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    kind.ends_with("javascript") || kind.ends_with("ecmascript")
}

impl Loader for Modules {
    fn load<'js>(&mut self, ctx: &Ctx<'js>, name: &str, _: Option<ImportAttributes<'js>>) -> rquickjs::Result<Module<'js, rquickjs::module::Declared>> {
        let got = ask("GET", name);
        let fail = |why: String| Exception::throw_type(ctx, &why);
        let source = if got.status != 200 {
            return Err(fail(format!("module {name}: status {}", got.status)));
        } else if got.kind.contains("json") {
            format!("export default JSON.parse(\"{}\");", quoted(&got.body))
        } else if is_script(&got.kind) {
            got.body
        } else {
            return Err(fail(format!("module {name} is {}, not a script", got.kind)));
        };
        let module = Module::declare(ctx.clone(), name, source)?;
        module.meta()?.set("url", name)?;
        Ok(module)
    }
}

fn host_fetch<'js>(ctx: Ctx<'js>, method: String, url: String) -> rquickjs::Result<Array<'js>> {
    let got = ask(&method, &url);
    let out = Array::new(ctx)?;
    out.set(0, got.status)?;
    out.set(1, got.url)?;
    out.set(2, got.kind)?;
    out.set(3, got.body)?;
    Ok(out)
}

fn host_url(input: String, base: String) -> Option<Vec<String>> {
    let url = if base.is_empty() { url::Url::parse(&input) } else { url::Url::parse(&base).and_then(|b| b.join(&input)) }.ok()?;
    let prefixed = |mark: char, part: Option<&str>| part.filter(|p| !p.is_empty()).map(|p| format!("{mark}{p}")).unwrap_or_default();
    Some(vec![
        url.as_str().to_string(),
        format!("{}:", url.scheme()),
        url.username().to_string(),
        url.password().unwrap_or("").to_string(),
        url.host_str().unwrap_or("").to_string(),
        url.port().map(|p| p.to_string()).unwrap_or_default(),
        url.path().to_string(),
        prefixed('?', url.query()),
        prefixed('#', url.fragment()),
    ])
}

fn host_random(length: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; length.min(65536)];
    // SAFETY: the buffer is as long as it says.
    unsafe { libc::getrandom(bytes.as_mut_ptr().cast(), bytes.len(), 0) };
    bytes
}

fn explain(ctx: &Ctx<'_>, error: rquickjs::Error) -> String {
    if !matches!(error, rquickjs::Error::Exception) {
        return error.to_string();
    }
    describe(ctx.catch())
}

fn describe(value: Value<'_>) -> String {
    if let Some(e) = value.as_object().and_then(|o| Exception::from_object(o.clone())) {
        return format!("{}\n{}", e.message().unwrap_or_default(), e.stack().unwrap_or_default());
    }
    value.get::<rquickjs::Coerced<String>>().map(|c| c.0).unwrap_or_else(|_| "an unprintable error".to_string())
}

/// Runs the promise jobs. One that throws is counted, and the rest still run.
fn jobs(ctx: &Ctx<'_>) {
    while let Err(error) = ctx.drain_jobs() {
        failed(&error.into_value(ctx).map(describe).unwrap_or_else(|e| e.to_string()));
    }
}

/// Runs the next script that another one has added to the page. Gives false when there is none.
fn run_added(ctx: &Ctx<'_>) -> rquickjs::Result<bool> {
    let globals = ctx.globals();
    let Some(script) = globals.get::<_, Function>("__nextScript")?.call::<_, Option<Array>>(())? else {
        return Ok(false);
    };
    let (module, url, text): (bool, String, Option<String>) = (script.get(0)?, script.get(1)?, script.get(2)?);
    let ok = run_script(ctx, module, &url, text);
    globals.get::<_, Function>("__done")?.call::<_, ()>((ok,))?;
    Ok(true)
}

/// Runs what is queued, until nothing is, or time is up: then it gives false.
fn drain(ctx: &Ctx<'_>, virtual_limit: f64, deadline: Instant) -> rquickjs::Result<bool> {
    let tick: Function = ctx.globals().get("__tick")?;
    loop {
        jobs(ctx);
        if Instant::now() > deadline {
            return Ok(false);
        }
        if run_added(ctx)? {
            continue;
        }
        match tick.call::<_, bool>((virtual_limit,)) {
            Ok(true) => {}
            Ok(false) => return Ok(true),
            Err(e) => failed(&explain(ctx, e)),
        }
    }
}

fn run_script(ctx: &Ctx<'_>, module: bool, url: &str, text: Option<String>) -> bool {
    let source = match text {
        Some(text) => text,
        None => {
            let got = ask("GET", url);
            if got.status != 200 || (module && !is_script(&got.kind)) {
                return false;
            }
            got.body
        }
    };
    let result = if module {
        Module::declare(ctx.clone(), url, source).and_then(|m| {
            m.meta()?.set("url", url.split('#').next().unwrap_or(url))?;
            m.eval().map(drop)
        })
    } else {
        let mut options = EvalOptions::default();
        options.strict = false;
        options.filename = Some(url.to_string());
        ctx.eval_with_options::<(), _>(source, options)
    };
    jobs(ctx);
    match result {
        Ok(()) => true,
        Err(e) => {
            failed(&format!("{url}: {}", explain(ctx, e)));
            false
        }
    }
}

/// What a page's scripts left behind.
struct Left {
    dom: String,
    goes: String,
    missed: u32,
}

/// Loads the page in a fresh engine and returns its DOM, as HTML, once it has gone quiet.
fn render(url: &str, html: &str, millis: u64) -> Result<Left, String> {
    let started = Instant::now();
    let deadline = started + Duration::from_millis(millis);
    // The engine itself stops a script here, one that never ends too. What it had made of the page by
    // then is still worth reading, so there is a little more time for that.
    let stop = Rc::new(Cell::new(deadline + Duration::from_millis(1500)));
    let stopped = Rc::new(Cell::new(false));
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    runtime.set_memory_limit(MEMORY as usize);
    runtime.set_max_stack_size(4 << 20);
    runtime.set_loader(Urls, Modules);
    runtime.set_interrupt_handler(Some(Box::new({
        let (stop, stopped) = (stop.clone(), stopped.clone());
        move || {
            let late = Instant::now() > stop.get();
            stopped.set(stopped.get() || late);
            late
        }
    })));
    runtime.set_host_promise_rejection_tracker(Some(Box::new(|_, _, reason, handled| {
        if handled {
            // It was told of this one before.
            ERRORS.set(ERRORS.get().saturating_sub(1));
        } else {
            failed(&format!("unhandled rejection: {}", describe(reason)));
        }
    })));
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    context.with(|ctx| {
        let run = || -> rquickjs::Result<Left> {
            let globals = ctx.globals();
            let host = Object::new(ctx.clone())?;
            host.set("fetch", Function::new(ctx.clone(), host_fetch)?)?;
            host.set("url", Function::new(ctx.clone(), host_url)?)?;
            host.set("soon", Function::new(ctx.clone(), |url: String| announce(&url))?)?;
            host.set("random", Function::new(ctx.clone(), host_random)?)?;
            host.set("now", Function::new(ctx.clone(), move || started.elapsed().as_secs_f64() * 1000.0)?)?;
            host.set("log", Function::new(ctx.clone(), |text: String| log(&text))?)?;
            host.set("error", Function::new(ctx.clone(), |text: String| failed(&text))?)?;
            globals.set("__host", host)?;
            ctx.eval::<(), _>(BUNDLE)?;
            let function = |name: &str| globals.get::<_, Function>(name);
            function("__load")?.call::<_, ()>((url, html))?;
            // Taken before any script of the page runs, which could put others in their place.
            let (ready, before, after) = (function("__ready")?, function("__run")?, function("__ran")?);
            let (serialize, missed, goes) = (function("__serialize")?, function("__missed")?, function("__goes")?);
            let scripts: Vec<Array> = function("__scripts")?.call(())?;
            // Each of these is run, unless time runs out first.
            for script in &scripts {
                if script.get::<Option<String>>(2)?.is_none() {
                    announce(&script.get::<String>(1)?);
                }
            }
            let mut whole = true;
            for (index, script) in scripts.iter().enumerate() {
                whole = Instant::now() <= deadline;
                if !whole {
                    break;
                }
                let (module, address, text): (bool, String, Option<String>) = (script.get(0)?, script.get(1)?, script.get(2)?);
                before.call::<_, ()>((index,))?;
                let ok = run_script(&ctx, module, &address, text);
                after.call::<_, ()>((index, ok))?;
                // Those that it wrote with document.write.
                while Instant::now() <= deadline && run_added(&ctx)? {}
            }
            // Timers run on virtual time, up to this many milliseconds after the page began.
            for (state, limit) in [("DOMContentLoaded", 500.0), ("load", 10_000.0)] {
                whole = whole && ready.call::<_, ()>((state,)).and_then(|()| drain(&ctx, limit, deadline)).unwrap_or_else(|e| {
                    failed(&explain(&ctx, e));
                    false
                });
            }
            whole &= !stopped.get();
            stop.set(Instant::now() + Duration::from_millis(2000));
            // As with time: scripts that used up their memory leave a page that still has to be written out.
            // SAFETY: the runtime of the context that this closure is lent.
            unsafe { rquickjs::qjs::JS_SetMemoryLimit(rquickjs::qjs::JS_GetRuntime(ctx.as_raw().as_ptr()), MEMORY + (256 << 20)) };
            let late = if whole { 0 } else { LATE };
            Ok(Left { dom: serialize.call(())?, goes: goes.call(())?, missed: missed.call::<_, u32>(())? & (LATE - 1) | late })
        };
        run().map_err(|e| explain(&ctx, e))
    })
}

/// The worker's whole life: jail itself, take one page from its input, run its scripts, and write what
/// they made of it. To `test` the jail it tries to get out instead.
pub fn worker(test: bool) -> ! {
    // Before any thread, as capabilities belong to a thread: run by root, a worker that is taken over
    // would otherwise keep them all. Then it dies with its parent, and is what the kernel kills first
    // where memory is short.
    // SAFETY: a version 3 header for this thread and two empty capability sets, and plain calls.
    let (free, parent) = unsafe {
        let header = [0x2008_0522u32, 0];
        let none = [0u32; 6];
        let dropped = check(libc::syscall(libc::SYS_capset, header.as_ptr(), none.as_ptr()));
        let tied = check(libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) as i64);
        (dropped.and(tied), libc::getppid() as usize)
    };
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    let run = move || -> io::Result<()> {
        // Nothing of the page has been read yet. Everything past this line is what a server chose.
        if free.and_then(|()| jail()).is_err() {
            std::process::exit(NO_JAIL);
        }
        if test {
            probe();
            return Ok(());
        }
        let (url, html, millis) = {
            let mut input = io::stdin().lock();
            let line = read_line(&mut input)?;
            let words: Vec<&str> = line.split(' ').collect();
            let ["JOB", from, url, html, millis] = words[..] else { return Err(bad("not a job")) };
            let [from, url, html, millis] = numbers([from, url, html, millis])?;
            if from != parent {
                return Err(bad("the parent ended before this was tied to it"));
            }
            (read_block(&mut input, url, MAX_URL)?, read_block(&mut input, html, MAX_BODY)?, millis as u64)
        };
        let left = render(&url, &html, millis).map_err(|e| {
            log(&e);
            bad("the engine failed")
        })?;
        let goes = if left.goes.len() > MAX_URL { "" } else { &left.goes };
        let mut out = io::stdout().lock();
        writeln!(out, "D {} {} {} {}", ERRORS.get(), left.missed, goes.len(), left.dom.len())?;
        out.write_all(goes.as_bytes())?;
        out.write_all(left.dom.as_bytes())?;
        out.flush()
    };
    // A thread of its own, for a stack that deep script needs, whatever called this.
    let done = std::thread::Builder::new().stack_size(16 << 20).spawn(run).ok().and_then(|t| t.join().ok());
    std::process::exit(if matches!(done, Some(Ok(()))) { 0 } else { 1 })
}
