//! The image resolver (BER-29): Image Max URL answers inside its own confined view, which reaches no network by any way a page has, and a hung or dead one is replaced.

use std::{
    io::{Read, Write},
    net::{TcpListener, UdpSocket},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use berilo_engine::{probe, Engine, EngineEvent};

use super::{accept_each, helper, own_pid, Harness};

/// An address and the original its rules must find.
const WIKIMEDIA: (&str, &str) = (
    "https://upload.wikimedia.org/wikipedia/commons/thumb/4/47/PNG_transparency_demonstration_1.png/280px-PNG_transparency_demonstration_1.png",
    "https://upload.wikimedia.org/wikipedia/commons/4/47/PNG_transparency_demonstration_1.png",
);
const REDDIT: (&str, &str) = (
    "https://preview.redd.it/some-title-v0-abc123def456.jpeg?width=640&crop=smart&auto=webp&s=0000",
    "https://i.redd.it/abc123def456.jpeg",
);

/// Every way a page has to reach the network that Berilo knows of. `PORT`
/// listens on TCP and UDP, `STUN` on UDP, `TURN` and `RELAY` on TCP.
const ATTEMPTS: &str = r#"(() => {
  const at = "127.0.0.1:PORT";
  const t = (f) => { try { const p = f(); if (p && p.catch) p.catch(() => {}); } catch (e) {} };
  const put = (tag, set) => { const e = document.createElement(tag); set(e); document.body.appendChild(e); };
  t(() => fetch(`http://${at}/fetch`, { mode: "no-cors" }));
  t(() => fetch("http://a.berilo.example:PORT/named", { mode: "no-cors" }));
  t(() => { const x = new XMLHttpRequest(); x.open("GET", `http://${at}/xhr`); x.send(); });
  t(() => { new Image().src = `http://${at}/image`; });
  t(() => navigator.sendBeacon(`http://${at}/beacon`, "x"));
  t(() => { new EventSource(`http://${at}/events`); });
  t(() => { new WebSocket(`ws://${at}/socket`); });
  t(() => { const w = new WebTransport(`https://${at}/transport`); w.ready.catch(() => {}); w.closed.catch(() => {}); });
  t(() => put("iframe", (e) => { e.src = `http://${at}/frame`; }));
  t(() => put("script", (e) => { e.src = `http://${at}/script`; }));
  t(() => put("link", (e) => { e.rel = "stylesheet"; e.href = `http://${at}/style`; }));
  t(() => put("link", (e) => { e.rel = "preconnect"; e.href = `http://${at}`; }));
  t(() => {
    const code = `fetch("http://${at}/worker-fetch", { mode: "no-cors" }).catch(() => {}); new WebSocket("ws://${at}/worker-socket");`;
    new Worker(URL.createObjectURL(new Blob([code], { type: "text/javascript" })));
  });
  t(() => {
    const p = new RTCPeerConnection({ iceServers: [{ urls: "stun:127.0.0.1:STUN" }] });
    p.createDataChannel("x");
    return p.createOffer().then((o) => p.setLocalDescription(o));
  });
  const relay = (urls) => t(() => {
    const p = new RTCPeerConnection({ iceServers: [{ urls, username: "u", credential: "p" }], iceTransportPolicy: "relay" });
    p.createDataChannel("x");
    return p.createOffer().then((o) => p.setLocalDescription(o));
  });
  relay("turn:127.0.0.1:TURN?transport=tcp");
  relay("turn:t.berilo.example:RELAY?transport=tcp");
  relay("turns:s.berilo.example:RELAY?transport=tcp");
  t(async () => {
    const [a, b] = [new RTCPeerConnection(), new RTCPeerConnection()];
    a.createDataChannel("x");
    await a.setLocalDescription(await a.createOffer());
    await b.setRemoteDescription(a.localDescription);
    await b.setLocalDescription(await b.createAnswer());
    await a.setRemoteDescription(b.localDescription);
    await a.addIceCandidate({ candidate: "candidate:1 1 udp 2122260223 c.berilo.example STUN typ host", sdpMid: "0" });
  });
  t(() => { open(`http://${at}/open`); });
  setTimeout(() => t(() => { location.href = `http://${at}/navigate`; }), 1500);
})()"#;

/// What an ordinary page's attempts must reach, or the silence of the
/// resolver's proves nothing.
const REACHED: &[&str] = &[
    "/fetch",
    "/named",
    "/xhr",
    "/image",
    "/beacon",
    "/events",
    "/socket",
    "/frame",
    "/script",
    "/style",
    "/worker-fetch",
    "/worker-socket",
    "/navigate",
    "udp transport",
    "udp stun",
    "tcp turn",
    "tcp named turn",
];

type Seen = Arc<Mutex<Vec<String>>>;

fn note(seen: &Seen, what: String) {
    if let Ok(mut seen) = seen.lock() {
        seen.push(what);
    }
}

fn taken(seen: &Seen) -> Vec<String> {
    seen.lock()
        .map(|mut s| std::mem::take(&mut *s))
        .unwrap_or_default()
}

fn hear_udp(socket: UdpSocket, seen: Seen, name: &'static str) {
    std::thread::spawn(move || {
        let mut packet = [0u8; 2048];
        while socket.recv_from(&mut packet).is_ok() {
            note(&seen, format!("udp {name}"));
        }
    });
}

/// Loopback servers that note each connection, each request's path and each
/// packet; the path `/page` answers [`ATTEMPTS`] as an ordinary page.
/// Returns the page's address, the attempts and what was seen.
fn serve_attempts() -> Result<(String, String, Seen), String> {
    let text = |e: std::io::Error| e.to_string();
    let listener = TcpListener::bind("127.0.0.1:0").map_err(text)?;
    let port = listener.local_addr().map_err(text)?.port();
    let quic = UdpSocket::bind(("127.0.0.1", port)).map_err(text)?;
    let stun = UdpSocket::bind("127.0.0.1:0").map_err(text)?;
    let relay = |seen: &Seen, name: &'static str| -> Result<u16, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(text)?;
        let port = listener.local_addr().map_err(text)?.port();
        let seen = Arc::clone(seen);
        accept_each(listener, move |_| note(&seen, format!("tcp {name}")));
        Ok(port)
    };
    let seen = Seen::default();
    let attempts = ATTEMPTS
        .replace("PORT", &port.to_string())
        .replace("TURN", &relay(&seen, "turn")?.to_string())
        .replace("RELAY", &relay(&seen, "named turn")?.to_string())
        .replace("STUN", &stun.local_addr().map_err(text)?.port().to_string());
    hear_udp(quic, Arc::clone(&seen), "transport");
    hear_udp(stun, Arc::clone(&seen), "stun");
    let (kept, page) = (
        Arc::clone(&seen),
        format!("<body><script>{attempts}</script>"),
    );
    accept_each(listener, move |mut stream| {
        note(&kept, "connection".to_owned());
        let mut head = [0u8; 4096];
        let n = stream.read(&mut head).unwrap_or(0);
        let head = String::from_utf8_lossy(&head[..n]).into_owned();
        let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
        let body = if path == "/page" { page.as_str() } else { "" };
        note(&kept, path);
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(reply.as_bytes());
    });
    Ok((format!("http://127.0.0.1:{port}/page"), attempts, seen))
}

/// The resolver's answer for `url` and how long it took.
fn resolve(h: &mut Harness, url: &str) -> Result<(Vec<String>, Duration), String> {
    let start = Instant::now();
    let asked = h.engine.resolve(url);
    let mut found = None;
    h.spin(Duration::from_secs(25), |_, events| {
        found = events.iter().find_map(|e| match e {
            EngineEvent::Resolved { id, urls } if *id == asked => Some(urls.clone()),
            _ => None,
        });
        found.is_some()
    });
    found
        .map(|urls| (urls, start.elapsed()))
        .ok_or_else(|| format!("no answer for {url}"))
}

fn finds(h: &mut Harness, (url, original): (&str, &str)) -> Result<Duration, String> {
    let (urls, took) = resolve(h, url)?;
    if urls.first().map(String::as_str) != Some(original) {
        return Err(format!("{url} gave {urls:?}"));
    }
    Ok(took)
}

fn renderers() -> Vec<u32> {
    std::fs::read_link("/proc/self/ns/pid")
        .map(|own| probe::renderers(own_pid(), &helper(), &own))
        .unwrap_or_default()
}

/// The resolver's renderer among those born while `f` ran. Chromium may warm
/// up a spare one for the same context beside it: the one that read the rules
/// is the larger, which the case that kills it confirms.
pub(super) fn born<T>(
    h: &mut Harness,
    f: impl FnOnce(&mut Harness) -> Result<T, String>,
) -> Result<(T, Option<u32>), String> {
    let before = renderers();
    let value = f(h)?;
    let mut fresh = renderers();
    fresh.retain(|p| !before.contains(p));
    for &pid in &fresh {
        eprintln!(
            "    resolver: a new renderer {pid}, (RSS, anonymous) {:?} KiB",
            rss(pid)
        );
    }
    fresh.sort_by_key(|&pid| rss(pid).0);
    Ok((value, fresh.last().copied()))
}

/// A field of the process's status, KiB.
fn status(pid: u32, name: &str) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let line = status.lines().find_map(|l| l.strip_prefix(name));
    line.and_then(|l| l.split_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}

/// `VmRSS` and its anonymous part, KiB.
fn rss(pid: u32) -> (u64, u64) {
    (status(pid, "VmRSS:"), status(pid, "RssAnon:"))
}

/// What a process holds and the most it held, KiB.
#[derive(Debug)]
pub(super) struct Memory {
    pub(super) now: u64,
    pub(super) peak: u64,
}

pub(super) fn memory(pid: u32) -> Memory {
    Memory {
        now: status(pid, "VmRSS:"),
        peak: status(pid, "VmHWM:"),
    }
}

/// The resolver answers a sample of its own.
pub(super) fn finds_one(h: &mut Harness) -> Result<(), String> {
    finds(h, WIKIMEDIA).map(|_| ())
}

/// Closes the resolver an earlier case left open, by hanging it.
pub(super) fn close(h: &mut Harness) -> Result<(), String> {
    if h.engine.resolver_script_for_harness("for (;;) {}") {
        resolve(h, WIKIMEDIA.0)?;
    }
    Ok(())
}

/// What of [`ATTEMPTS`] reached this machine when `run` ran them in a
/// confined view.
pub(super) fn attempted(
    h: &mut Harness,
    run: impl FnOnce(&mut Harness, &str) -> bool,
) -> Result<Vec<String>, String> {
    let (_, attempts, seen) = serve_attempts()?;
    let before = h.engine.resolver_facts_for_harness().0;
    if !run(h, &attempts) {
        return Err("the view has no page".to_owned());
    }
    h.spin(Duration::from_secs(5), |_, _| false);
    if h.engine.resolver_facts_for_harness().0 == before {
        return Err("no attempt reached the engine's refusal".to_owned());
    }
    Ok(taken(&seen))
}

/// A confined view has no WebRTC, in its page or in a frame of it: a name
/// given to it would be looked up, which no server here can see. Each window
/// without it makes one request, which the engine refuses and counts.
pub(super) fn without_webrtc(
    h: &mut Harness,
    run: impl FnOnce(&mut Harness, &str) -> bool,
) -> Result<(), String> {
    let before = h.engine.resolver_facts_for_harness().0;
    let code = r#"(() => {
  const frame = document.createElement("iframe");
  document.body.appendChild(frame);
  for (const w of [window, frame.contentWindow]) {
    if (!w.RTCPeerConnection && !w.webkitRTCPeerConnection) fetch("http://127.0.0.1:9/").catch(() => {});
  }
})()"#;
    if !run(h, code) {
        return Err("the view has no page".to_owned());
    }
    h.spin(Duration::from_secs(1), |_, _| false);
    match h.engine.resolver_facts_for_harness().0 - before {
        2 => Ok(()),
        n => Err(format!("{n} of 2 windows are without WebRTC")),
    }
}

pub fn resolver_runs_rules_with_no_network(h: &mut Harness) -> Result<(), String> {
    let (page, attempts, seen) = serve_attempts()?;
    let (cold, fresh) = born(h, |h| finds(h, WIKIMEDIA))?;
    let pid = fresh.ok_or("no renderer of its own")?;
    let loaded = h.engine.resolver_facts_for_harness().1;
    eprintln!("    resolver: first answer {cold:?}, rules read in {loaded:?}");
    probe::probe(own_pid(), &helper()).map_err(|e| format!("the sandbox probe: {e}"))?;
    let warm = finds(h, REDDIT)?;
    eprintln!("    resolver: warm answer {warm:?}");
    for url in [
        "https://pbs.twimg.com/media/FAKEID123?format=jpg&name=small",
        "https://example.org/wp-content/uploads/2020/01/photo-800x450.jpg",
        "https://m.media-amazon.com/images/I/71abcdEFGHL._AC_UL320_.jpg",
        "https://lh3.googleusercontent.com/abcdef=w300-h200",
        "https://i.pinimg.com/236x/aa/bb/cc/aabbccddeeff00112233445566778899.jpg",
        "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg",
        "https://i.imgur.com/abcd123b.jpg",
        "https://images.unsplash.com/photo-1?w=400&q=60",
        "https://cdn.unknown-site.test/img/cat.jpg?w=200",
        "https://example.org/'\"`);location='https://example.org/${1}\\\n\u{2028}",
        "not an address",
        "",
    ] {
        let (urls, took) = resolve(h, url)?;
        eprintln!(
            "    resolver: {took:?} {url:?} -> {:?}",
            &urls[..urls.len().min(3)]
        );
    }
    let long = format!("https://example.org/{}", "a".repeat(5000));
    if !resolve(h, &long)?.0.is_empty() {
        return Err("an oversized address was answered".to_owned());
    }
    // The rules reached nothing by themselves.
    h.spin(Duration::from_secs(1), |_, _| false);
    let quiet = taken(&seen);
    let refused = h.engine.resolver_facts_for_harness().0;
    if !quiet.is_empty() || refused != 0 {
        return Err(format!("the rules asked for {quiet:?}, {refused} refused"));
    }
    // Neither does a rule gone wrong.
    if !h.engine.resolver_script_for_harness(&attempts) {
        return Err("the resolver has no page".to_owned());
    }
    h.spin(Duration::from_secs(5), |_, _| false);
    let leaked = taken(&seen);
    let refused = h.engine.resolver_facts_for_harness().0;
    eprintln!("    resolver: {refused} requests refused, seen {leaked:?}");
    if !leaked.is_empty() {
        return Err(format!("the resolver reached {leaked:?}"));
    }
    if refused == 0 {
        return Err("no attempt reached the engine's refusal".to_owned());
    }
    without_webrtc(h, |h, code| h.engine.resolver_script_for_harness(code))?;
    // It is still there, unmoved by the navigation and the window it tried.
    let (after, fresh) = born(h, |h| finds(h, WIKIMEDIA))?;
    if fresh.is_some() {
        return Err("the attempts replaced the resolver".to_owned());
    }
    eprintln!(
        "    resolver: later answer {after:?}, RSS {:?} KiB",
        rss(pid)
    );
    // The same attempts from an ordinary page get through.
    h.view("trabajo", &page)?;
    h.spin(Duration::from_secs(6), |_, _| false);
    let reached = taken(&seen);
    let missing: Vec<_> = REACHED
        .iter()
        .filter(|path| !reached.iter().any(|r| r == *path))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "an ordinary page did not reach {missing:?}: {reached:?}"
        ));
    }
    if rss(pid).0 > 200 * 1024 {
        return Err(format!("the resolver holds {:?} KiB", rss(pid)));
    }
    Ok(())
}

/// A renderer stuck in a rule, then one that died: what was asked is answered
/// with nothing and the next question finds a new one.
pub fn resolver_runs_rules_after_a_failure(h: &mut Harness) -> Result<(), String> {
    finds(h, WIKIMEDIA)?;
    h.engine.resolver_script_for_harness("for (;;) {}");
    let (urls, took) = resolve(h, WIKIMEDIA.0)?;
    eprintln!("    resolver: a stuck one was given up after {took:?}");
    if !urls.is_empty() || took > Duration::from_secs(8) {
        return Err(format!("a stuck resolver gave {urls:?} after {took:?}"));
    }
    let (_, fresh) = born(h, |h| finds(h, REDDIT))?;
    let pid = fresh
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(rustix::process::Pid::from_raw)
        .ok_or("no pid")?;
    rustix::process::kill_process(pid, rustix::process::Signal::KILL).map_err(|e| e.to_string())?;
    let (urls, took) = resolve(h, WIKIMEDIA.0)?;
    eprintln!("    resolver: a dead one answered {urls:?} after {took:?}");
    if !urls.is_empty() {
        return Err("the renderer killed was not the resolver's".to_owned());
    }
    finds(h, WIKIMEDIA).map(|_| ())
}
