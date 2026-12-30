//! Page scripts, for `--js`. They run in QuickJS, in `../js/src/lib.rs`, in a process of its own that has
//! no network. Every URL they want is checked and fetched here. That crate's functions carry no contract
//! here, so a verdict takes it on trust that they are safe to call.

use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::{
    Home, MAX_REDIRECTS, MAX_URL, Reply, TOTAL_SECS, Target, escape, exchange, header, is_refused, is_text, media_type, resolve, split_url,
    status_of, time_left,
};

// As in conn.rs: Rattle calls the crate through `js/engine.rt`, and rustc uses the crate itself.
#[cfg(not(feature = "cargo"))]
mod engine;
#[cfg(feature = "cargo")]
use scry_js as engine;

const MAX_REQUESTS: u32 = 300;
/// Bytes of all replies together.
const MAX_FETCHED: usize = 32 << 20;
/// The longest that scripts may take, and what is kept of the time for everything to print the page.
const MOST_MILLIS: u64 = 20_000;
const LAST_MILLIS: u64 = 2_000;

/// The page's own scripts are asked for before the engine wants them, so that it does not wait for one
/// after another: at most this many, this many at a time.
const MOST_EARLY: usize = 40;
const AT_ONCE: usize = 6;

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

/// Connects for a request that a script made. `at_home` stays true only as long as every hop of the
/// request has gone to the page's own address.
fn connect(target: &Target, home: &Option<Home>, at_home: &mut bool, started: Instant) -> Result<TcpStream, Failure> {
    if let Some(home) = home {
        // Clouds hand out credentials on link-local addresses, which no page has a use for.
        let link_local = matches!(home.address.ip().to_canonical(), IpAddr::V4(v4) if v4.is_link_local());
        if *at_home && !link_local && target.https == home.https && target.authority.eq_ignore_ascii_case(&home.authority) {
            // The name is not looked up again, so it cannot lead to another address now.
            return TcpStream::connect_timeout(&home.address, time_left(started)?).map_err(|_| Failure::Here);
        }
    }
    *at_home = false;
    for address in look_up(&target.authority, time_left(started)?)? {
        if is_refused(address.ip()) {
            continue;
        }
        if let Ok(stream) = TcpStream::connect_timeout(&address, time_left(started)?) {
            return Ok(stream);
        }
    }
    Err(Failure::Here)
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

/// One GET for a script of `page`, following redirects, each hop checked on its own.
fn get(start: &str, page: &Target, home: &Option<Home>, ca_file: &str, started: Instant) -> Result<Answer, Failure> {
    let origin = format!("{}://{}", if page.https { "https" } else { "http" }, page.host);
    let mut url = start.to_string();
    let mut at_home = true;
    for _ in 0..=MAX_REDIRECTS {
        let target = split_url(&url)?;
        // As in browsers, a page that came safely runs nothing that did not.
        if page.https && !target.https {
            return Err(Failure::AsInBrowsers);
        }
        let socket = connect(&target, home, &mut at_home, started)?;
        let same = target.https == page.https && target.authority.eq_ignore_ascii_case(&page.authority);
        let from = if same { String::new() } else { format!("Origin: {origin}\r\n") };
        // HTTP/1.1 has servers say where the reply ends, so that one cut short is noticed.
        let Reply { head, body, cut } = exchange(socket, &target, ca_file, "1.1", &format!("Accept: */*\r\n{from}"), started)?;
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

type Early = (String, mpsc::Receiver<Result<Answer, Failure>>);

/// Asks for the scripts at `urls`, each through `get` as if the engine had asked for it, and gives where
/// each answer will arrive.
fn ask_early(urls: &[String], page_url: &str, home: &Option<Home>, ca_file: &str, started: Instant) -> Vec<Early> {
    let mut waiting: Vec<Early> = Vec::new();
    let mut jobs: Vec<Vec<(String, mpsc::Sender<Result<Answer, Failure>>)>> = (0..AT_ONCE).map(|_| Vec::new()).collect();
    for url in urls {
        let web = url.starts_with("https://") || url.starts_with("http://");
        if waiting.len() == MOST_EARLY || !web || url.len() > MAX_URL || waiting.iter().any(|(other, _)| other == url) {
            continue;
        }
        let (send, receive) = mpsc::channel();
        jobs[waiting.len() % AT_ONCE].push((url.clone(), send));
        waiting.push((url.clone(), receive));
    }
    for job in jobs.into_iter().filter(|job| !job.is_empty()) {
        let (page_url, home, ca_file) = (page_url.to_string(), home.clone(), ca_file.to_string());
        std::thread::spawn(move || {
            let Ok(page) = split_url(&page_url) else { return };
            for (url, send) in job {
                let _ = send.send(get(&url, &page, &home, &ca_file, started));
            }
        });
    }
    waiting
}

/// "1 thing" or "2 things".
fn count(number: u32, one: &str, more: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { more })
}

/// Runs the scripts of the page at `url`, whose text is `html`.
pub fn run(url: &str, html: &str, scripts: &[String], home: &Option<Home>, ca_file: &str, started: Instant) -> Result<Outcome, String> {
    let page = split_url(url)?;
    let left = Duration::from_secs(TOTAL_SECS).saturating_sub(started.elapsed()).as_millis() as u64;
    let left = left.saturating_sub(LAST_MILLIS).min(MOST_MILLIS);
    // The scripts wait for each reply, so none may take longer than they have: what they had made of the
    // page by then would be lost. So this is the start that leaves only their time.
    let started = (Instant::now() + Duration::from_millis(left)).checked_sub(Duration::from_secs(TOTAL_SECS)).unwrap_or(started);
    let mut early: Vec<Early> = Vec::new();
    let mut js = engine::start(url, html, left);
    let mut requests = 0;
    let mut failed = 0;
    let mut unsent = 0;
    let mut fetched = 0;
    loop {
        let step = engine::next(&mut js);
        // The engine is jailed, so the page's scripts will run.
        if step == 4 {
            early = ask_early(scripts, url, home, ca_file, started);
            continue;
        }
        if step != 1 && step != 2 {
            if step == 3 {
                break;
            }
            return Ok(Outcome { html: None, note: engine::failure(&js).to_string(), goes: String::new() });
        }
        let wanted = engine::url(&js).to_string();
        let mut answer = Err(Failure::Here);
        if step == 2 {
            unsent += 1;
        } else {
            requests += 1;
            if requests <= MAX_REQUESTS && fetched < MAX_FETCHED {
                answer = match early.iter().position(|(url, _)| *url == wanted) {
                    // It ends in time, as `get` does.
                    Some(at) => early.remove(at).1.recv().unwrap_or(Err(Failure::Here)),
                    None => get(&wanted, &page, home, ca_file, started),
                };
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
                fetched += answer.body.len();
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
