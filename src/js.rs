//! Page scripts, for `--js`. They run in QuickJS, in `../js/src/lib.rs`, in a process of its own that has
//! no network. Every URL they want is checked and fetched here. That crate's functions carry no contract
//! here, so a verdict takes it on trust that they are safe to call.

use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::conn::Conn;
use super::{
    Home, MAX_REDIRECTS, Reply, TOTAL_SECS, Target, escape, exchange, header, is_refused, is_text, media_type, resolve, split_url,
    status_of, time_left,
};

// As in conn.rs: Rattle calls the crate through `js/engine.rt`, and rustc uses the crate itself.
#[cfg(not(feature = "cargo"))]
mod engine;
#[cfg(feature = "cargo")]
use scry_js as engine;

const MAX_REQUESTS: u32 = 300;
/// Bytes of all replies together. ponytail: those that come at once share what is left, so near the limit a
/// later script can take what an earlier one needed. Keep some back for the next in turn if pages get there.
const MAX_FETCHED: i64 = 32 << 20;
/// How many of the scripts that the page names are fetched at once, and how many connections are kept.
const MAX_HELPERS: usize = 6;
const MAX_IDLE: usize = 32;
/// The longest that scripts may take, and what is kept of the time for everything to print the page.
const MOST_MILLIS: u64 = 20_000;
const LAST_MILLIS: u64 = 2_000;

/// What the scripts made of the page.
pub struct Outcome {
    /// The page as they left it, as HTML, unless they came to nothing.
    pub html: Option<String>,
    /// What to say about it, in Scry's own words: nothing here is from the page.
    pub note: String,
    /// Where a script wanted to go instead, or nothing. This is from the page.
    pub goes: String,
}

/// This process is the engine, not Scry. With `test` it shows what the engine's jail refuses.
pub fn serve(test: bool) -> ! {
    engine::worker(test)
}

/// Why a script did not get what it asked for. It is told neither, as it could learn from that what is
/// on this network.
enum Failure {
    /// A browser would not have let it have that either.
    AsInBrowsers,
    Here,
}

impl From<String> for Failure {
    fn from(_: String) -> Failure {
        Failure::Here
    }
}

/// Looks a name up. The system's own lookup has no time limit, and a name that a script chose must not
/// cost the page that is there already.
fn look_up(authority: &str, left: Duration) -> Result<Vec<SocketAddr>, Failure> {
    let (send, receive) = mpsc::channel();
    let authority = authority.to_string();
    std::thread::spawn(move || {
        let _ = send.send(authority.to_socket_addrs().map(|found| found.collect::<Vec<SocketAddr>>()));
    });
    receive.recv_timeout(left).map_err(|_| Failure::Here)?.map_err(|_| Failure::Here)
}

/// A connection that has no request under way.
struct Open {
    https: bool,
    authority: String,
    address: SocketAddr,
    conn: Conn,
}

/// Fetches what the scripts of one page want. Its threads share it.
struct Fetcher {
    page: Target,
    home: Option<Home>,
    ca_file: String,
    started: Instant,
    /// What is left of `MAX_FETCHED`.
    allowance: Arc<AtomicI64>,
    idle: Mutex<Vec<Open>>,
}

/// A script that the page names, to fetch before its turn.
struct Job {
    url: String,
    answer: Sender<Result<Answer, Failure>>,
}

struct Answer {
    status: u32,
    kind: String,
    url: String,
    body: Vec<u8>,
}

fn is_script(kind: &str) -> bool {
    let kind = media_type(kind);
    kind.ends_with("javascript") || kind.ends_with("ecmascript")
}

impl Fetcher {
    /// The addresses that a request may go to: each was checked for this very request. `at_home` stays
    /// true only as long as every hop of it has gone to the page's own address.
    fn addresses(&self, target: &Target, at_home: &mut bool) -> Result<Vec<SocketAddr>, Failure> {
        if let Some(home) = &self.home {
            // Clouds hand out credentials on link-local addresses, which no page has a use for.
            let link_local = matches!(home.address.ip().to_canonical(), IpAddr::V4(v4) if v4.is_link_local());
            if *at_home && !link_local && target.https == home.https && target.authority.eq_ignore_ascii_case(&home.authority) {
                // The name is not looked up again, so it cannot lead to another address now.
                return Ok(vec![home.address]);
            }
        }
        *at_home = false;
        let found = look_up(&target.authority, time_left(self.started)?)?;
        Ok(found.into_iter().filter(|address| !is_refused(address.ip())).collect())
    }

    /// An idle connection to the server of `target` at one of `addresses`. It is taken out of the list, so
    /// that nobody else uses it.
    fn take_idle(&self, target: &Target, addresses: &[SocketAddr]) -> Option<Open> {
        let mut idle = self.idle.lock().unwrap();
        loop {
            let at = idle.iter().position(|open| {
                open.https == target.https && open.authority.eq_ignore_ascii_case(&target.authority) && addresses.contains(&open.address)
            })?;
            let open = idle.remove(at);
            if open.conn.is_quiet() {
                return Some(open);
            }
        }
    }

    fn open(&self, target: &Target, addresses: &[SocketAddr]) -> Result<Open, Failure> {
        for &address in addresses {
            if let Ok(socket) = TcpStream::connect_timeout(&address, time_left(self.started)?) {
                let allowance = Some(self.allowance.clone());
                let conn = Conn::new(socket, target.https, &target.name, &self.ca_file, allowance, time_left(self.started)?)?;
                return Ok(Open { https: target.https, authority: target.authority.clone(), address, conn });
            }
        }
        Err(Failure::Here)
    }

    /// One GET to one of `addresses`, over an idle connection if there is one.
    fn exchange(&self, target: &Target, addresses: &[SocketAddr], lines: &str) -> Result<Reply, Failure> {
        if let Some(mut open) = self.take_idle(target, addresses) {
            let reply = exchange(&mut open.conn, target, lines, true, self.started);
            // One that the server gave up just then is no failure. The request is sent once more, over a new one.
            if !open.conn.is_gone() {
                return Ok(self.keep(open, reply?));
            }
        }
        let mut open = self.open(target, addresses)?;
        let reply = exchange(&mut open.conn, target, lines, true, self.started)?;
        Ok(self.keep(open, reply))
    }

    /// Keeps the connection for later, if the reply that came over it leaves it free.
    fn keep(&self, open: Open, reply: Reply) -> Reply {
        if reply.free {
            let mut idle = self.idle.lock().unwrap();
            if idle.len() >= MAX_IDLE {
                idle.remove(0);
            }
            idle.push(open);
        }
        reply
    }

    /// One GET for a script of the page, following redirects, each hop checked on its own.
    fn get(&self, start: &str) -> Result<Answer, Failure> {
        let page = &self.page;
        let origin = format!("{}://{}", if page.https { "https" } else { "http" }, page.host);
        let mut url = start.to_string();
        let mut at_home = true;
        for _ in 0..=MAX_REDIRECTS {
            if self.allowance.load(Ordering::SeqCst) <= 0 {
                return Err(Failure::Here);
            }
            let target = split_url(&url)?;
            // As in browsers, a page that came safely runs nothing that did not.
            if page.https && !target.https {
                return Err(Failure::AsInBrowsers);
            }
            let addresses = self.addresses(&target, &mut at_home)?;
            let same = target.https == page.https && target.authority.eq_ignore_ascii_case(&page.authority);
            let from = if same { String::new() } else { format!("Origin: {origin}\r\n") };
            let Reply { head, body, cut, .. } = self.exchange(&target, &addresses, &format!("Accept: */*\r\n{from}"))?;
            let status = status_of(&head)?;
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                url = escape(&resolve(&url, header(&head, "location").ok_or(Failure::Here)?));
                continue;
            }
            let coded = |name: &str, fine: &str| header(&head, name).is_some_and(|c| !c.eq_ignore_ascii_case("identity") && !c.eq_ignore_ascii_case(fine));
            let kind = header(&head, "content-type").unwrap_or("").to_string();
            // Half a script must not run, nor half an answer be taken for all of it.
            if cut || coded("transfer-encoding", "chunked") || coded("content-encoding", "identity") {
                return Err(Failure::Here);
            }
            if !(kind.is_empty() || is_text(&kind) || is_script(&kind)) {
                return Err(Failure::Here);
            }
            // As in browsers, what another origin sends is the page's to read only if that origin says so.
            // A script from there is run, not read.
            let allowed = header(&head, "access-control-allow-origin").is_some_and(|who| who == "*" || who == origin);
            if !same && !allowed && !is_script(&kind) {
                return Err(Failure::AsInBrowsers);
            }
            return Ok(Answer { status, kind, url, body });
        }
        Err(Failure::Here)
    }

    /// The life of a thread that fetches scripts before their turn.
    fn help(&self, jobs: &Mutex<Receiver<Job>>) {
        loop {
            let next = jobs.lock().unwrap().recv();
            let Ok(job) = next else { return };
            let _ = job.answer.send(self.get(&job.url));
        }
    }
}

/// "1 thing" or "2 things".
fn count(number: u32, one: &str, more: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { more })
}

/// Runs the scripts of the page at `url`, whose text is `html`.
pub fn run(url: &str, html: &str, home: &Option<Home>, ca_file: &str, started: Instant) -> Result<Outcome, String> {
    let page = split_url(url)?;
    let left = Duration::from_secs(TOTAL_SECS).saturating_sub(started.elapsed()).as_millis() as u64;
    let left = left.saturating_sub(LAST_MILLIS).min(MOST_MILLIS);
    // The scripts wait for each reply, so none may take longer than they have: what they had made of the
    // page by then would be lost. So this is the start that leaves only their time.
    let started = (Instant::now() + Duration::from_millis(left)).checked_sub(Duration::from_secs(TOTAL_SECS)).unwrap_or(started);
    let mut js = engine::start(url, html, left);
    let fetcher = Arc::new(Fetcher {
        page,
        home: home.clone(),
        ca_file: ca_file.to_string(),
        started,
        allowance: Arc::new(AtomicI64::new(MAX_FETCHED)),
        idle: Mutex::new(Vec::new()),
    });
    let (jobs, waiting) = mpsc::channel();
    let waiting = Arc::new(Mutex::new(waiting));
    let mut helpers = 0;
    // What the helpers fetch or have fetched, until its turn comes.
    let mut early: Vec<(String, Receiver<Result<Answer, Failure>>)> = Vec::new();
    let mut requests = 0;
    let mut failed = 0;
    let mut unsent = 0;
    loop {
        let step = engine::next(&mut js);
        if step != 1 && step != 2 && step != 4 {
            if step == 3 {
                break;
            }
            return Ok(Outcome { html: None, note: engine::failure(&js).to_string(), goes: String::new() });
        }
        let wanted = engine::url(&js).to_string();
        if step == 4 {
            // It is counted now, and not when its turn comes. One too many is refused then.
            if requests < MAX_REQUESTS {
                requests += 1;
                if helpers < MAX_HELPERS {
                    helpers += 1;
                    let (fetcher, waiting) = (fetcher.clone(), waiting.clone());
                    std::thread::spawn(move || fetcher.help(&waiting));
                }
                let (answer, later) = mpsc::channel();
                let _ = jobs.send(Job { url: wanted.clone(), answer });
                early.push((wanted, later));
            }
            continue;
        }
        let mut answer = Err(Failure::Here);
        if step == 2 {
            unsent += 1;
        } else {
            if let Some(at) = early.iter().position(|(url, _)| *url == wanted) {
                let left = Duration::from_secs(TOTAL_SECS).saturating_sub(started.elapsed());
                answer = early.remove(at).1.recv_timeout(left).unwrap_or(Err(Failure::Here));
            } else {
                requests += 1;
                if requests <= MAX_REQUESTS {
                    answer = fetcher.get(&wanted);
                }
            }
            // What a browser would lack too is not missing from the page.
            failed += match &answer {
                Ok(answer) => u32::from(answer.status >= 400 && !matches!(answer.status, 401 | 404 | 410)),
                Err(Failure::AsInBrowsers) => 0,
                Err(Failure::Here) => 1,
            };
        }
        match answer {
            Ok(answer) => {
                engine::reply(&mut js, answer.status, &answer.kind, &answer.url, &answer.body);
            }
            Err(_) => {
                engine::reply(&mut js, 0, "", "", b"");
            }
        };
    }
    let mut lacks = Vec::new();
    let missed = engine::missed(&js);
    if missed & 64 != 0 {
        lacks.push("scripts were still at work when time ran out".to_string());
    }
    if unsent > 0 {
        lacks.push(format!("{} not sent, as scry sends only GET", count(unsent, "request", "requests")));
    }
    if failed > 0 {
        lacks.push(format!("{failed} of {} failed", count(requests, "request", "requests")));
    }
    let errors = engine::errors(&js);
    if errors > 0 {
        lacks.push(count(errors, "script error", "script errors"));
    }
    let kinds = ["live connections", "background workers", "drawings", "frames", "the deepest parts", "headers that its scripts set"];
    let kinds: Vec<&str> = kinds.into_iter().enumerate().filter(|&(bit, _)| missed & (1 << bit) != 0).map(|(_, kind)| kind).collect();
    if !kinds.is_empty() {
        lacks.push(format!("scry leaves out {}", kinds.join(", ")));
    }
    let note = if lacks.is_empty() {
        format!("run, {}", count(requests, "request", "requests"))
    } else {
        format!("run, but parts of the page may be missing: {}", lacks.join("; "))
    };
    Ok(Outcome { html: Some(engine::dom(&js).to_string()), note, goes: engine::goes(&js).to_string() })
}
