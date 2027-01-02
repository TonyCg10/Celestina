//! Harness cases of the person's policy (threat model 11, P1 to P7 and C1): each value proved on a page, not only accepted.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use berilo_engine::{
    Answer, AutoplayPolicy, Engine, EngineEvent, HttpPolicy, PhishingPolicy, Policy, ProxyPolicy,
    Request, RequestId, SecureDns, ViewId, WebRtcPolicy,
};

use super::{
    accept_each, click_at, next_request, serve, serve_redirect, title, Harness, FRAME_PHISH,
};

const WAIT: Duration = Duration::from_secs(8);

/// The first line of every request a server got.
type Seen = Arc<Mutex<Vec<String>>>;

/// Every value of the policy, for the preferences.
fn every_value() -> Vec<Policy> {
    let base = Policy::default;
    let mut all = vec![
        Policy {
            preload: true,
            ..base()
        },
        Policy {
            third_party_cookies: true,
            ..base()
        },
        Policy {
            min_font: 12,
            ..base()
        },
        Policy {
            min_font: 14,
            ..base()
        },
        Policy {
            frame_rate: 30,
            ..base()
        },
        Policy {
            zoom: 125,
            ..base()
        },
    ];
    for dns in [
        SecureDns::Cloudflare,
        SecureDns::Quad9,
        SecureDns::Mullvad,
        SecureDns::Own("https://dns.quad9.net/dns-query{?dns}".to_owned()),
    ] {
        all.push(Policy { dns, ..base() });
    }
    for proxy in [
        ProxyPolicy::System,
        ProxyPolicy::Server("http://127.0.0.1:9".to_owned()),
        ProxyPolicy::Server("socks5://127.0.0.1:9".to_owned()),
    ] {
        all.push(Policy { proxy, ..base() });
    }
    for webrtc in [WebRtcPolicy::Hidden, WebRtcPolicy::All] {
        all.push(Policy { webrtc, ..base() });
    }
    for autoplay in [AutoplayPolicy::Sound, AutoplayPolicy::Never] {
        all.push(Policy { autoplay, ..base() });
    }
    all.push(base());
    all
}

/// CEF takes every value, on a profile already open and on a new one.
pub fn prefs_all_accepted(h: &mut Harness) -> Result<(), String> {
    let open = h.root.join("prefs");
    h.engine.data_session(&open).map_err(|e| e.to_string())?;
    for (n, policy) in every_value().into_iter().enumerate() {
        h.engine
            .set_policy(&policy)
            .and_then(|()| h.engine.data_session(&h.root.join(format!("prefs-{n}"))))
            .map_err(|e| format!("{policy:?}: {e}"))?;
    }
    Ok(())
}

/// Runs `f` under `policy` and puts the default back.
fn under(
    h: &mut Harness,
    policy: Policy,
    f: impl FnOnce(&mut Harness) -> Result<(), String>,
) -> Result<(), String> {
    h.engine.set_policy(&policy).map_err(|e| e.to_string())?;
    let result = f(h);
    h.engine
        .set_policy(&Policy::default())
        .map_err(|e| e.to_string())?;
    result
}

/// A server that keeps the first line of every request and answers `html`.
pub(super) fn listen(html: &'static str) -> Result<(u16, Seen), String> {
    listen_on(0, html)
}

fn listen_on(port: u16, html: &'static str) -> Result<(u16, Seen), String> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let lines = Arc::clone(&seen);
    accept_each(listener, move |mut stream| {
        let mut request = [0u8; 4096];
        let n = stream.read(&mut request).unwrap_or(0);
        let text = String::from_utf8_lossy(&request[..n]).into_owned();
        if let (Some(line), Ok(mut seen)) = (text.lines().next(), lines.lock()) {
            seen.push(line.to_owned());
        }
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
            html.len()
        );
        let _ = stream.write_all(reply.as_bytes());
    });
    Ok((port, seen))
}

/// Names a proxy in the harness's own environment before CEF starts. Nothing
/// listens there until its case runs: `no_remote_debugging` counts every
/// listener of this process.
pub fn environment_proxy() {
    // Below the kernel's own range (32768 up), or an outgoing connection may
    // take it before the case listens.
    let first = 20_000 + (std::process::id() % 10_000) as u16;
    let free = (first..32_000).find(|port| TcpListener::bind(("127.0.0.1", *port)).is_ok());
    if let Some(port) = free {
        // Called by `main` before any thread of CEF starts.
        std::env::set_var("http_proxy", format!("http://127.0.0.1:{port}"));
        std::env::set_var("https_proxy", format!("http://127.0.0.1:{port}"));
    }
}

/// The proxy the environment names, listening from the first case that wants
/// it, and what it was asked.
fn listen_as_environment_proxy() -> Result<Seen, String> {
    static PROXY: OnceLock<Result<Seen, String>> = OnceLock::new();
    PROXY
        .get_or_init(|| {
            let named = std::env::var("http_proxy").map_err(|e| e.to_string())?;
            let port = named.rsplit(':').next().and_then(|p| p.parse().ok());
            let (_, seen) = listen_on(port.ok_or("no port")?, "<title>proxied</title>")?;
            Ok(seen)
        })
        .clone()
}

/// `*.berilo.example` answers on this machine: a public name for the checks
/// that spare local hosts.
pub const RESOLVER: &str = "MAP *.berilo.example 127.0.0.1";

/// Direct ignores the proxy of the environment, "system" takes it, a named
/// server takes everything; all on a live profile and on a new one.
pub fn proxy_follows_the_policy(h: &mut Harness) -> Result<(), String> {
    let port = serve("<title>direct</title>")?;
    listen_as_environment_proxy()?;
    let (server, seen) = listen("<title>manual</title>")?;
    let url = format!("http://web.berilo.example:{port}/");
    let cases = [
        (ProxyPolicy::Direct, "direct"),
        (ProxyPolicy::System, "proxied"),
        (
            ProxyPolicy::Server(format!("http://127.0.0.1:{server}")),
            "manual",
        ),
        (ProxyPolicy::Direct, "direct"),
    ];
    for (n, (proxy, wanted)) in cases.into_iter().enumerate() {
        let policy = Policy {
            proxy,
            http: HttpPolicy::Allow,
            ..Policy::default()
        };
        let url = url.clone();
        under(h, policy, |h| {
            for profile in ["proxy".to_owned(), format!("proxy-{n}")] {
                let view = h.view(&profile, &format!("{url}?{n}"))?;
                if title(h, view, wanted, WAIT).is_none() {
                    return Err(format!(
                        "{profile}, step {n}: {wanted} wanted, got {:?}",
                        h.titles.get(&view)
                    ));
                }
                h.engine.close(view);
            }
            Ok(())
        })?;
    }
    let through = seen.lock().map(|s| s.len()).unwrap_or(0);
    if through < 2 {
        return Err(format!("the named server saw {through} requests"));
    }
    Ok(())
}

/// What belongs to no page (site icons, filter lists) goes where the policy
/// sends pages, also after it changes. The host is a public name, which
/// Chromium does not spare from a proxy as it does loopback; without one it
/// answers on this machine and gets a TLS greeting there.
pub fn fetches_follow_the_proxy(h: &mut Harness) -> Result<(), String> {
    let (port, direct) = listen("")?;
    let environment = listen_as_environment_proxy()?;
    let (server, manual) = listen("")?;
    let count = |seen: &Seen| seen.lock().map(|s| s.len()).unwrap_or(0);
    let named = || ProxyPolicy::Server(format!("http://127.0.0.1:{server}"));
    let mut wrong = Vec::new();
    for (n, (proxy, wanted)) in [
        (ProxyPolicy::Direct, 0),
        (named(), 2),
        (ProxyPolicy::System, 1),
        (ProxyPolicy::Direct, 0),
        (named(), 2),
    ]
    .into_iter()
    .enumerate()
    {
        let label = format!("step {n}, {proxy:?}");
        let policy = Policy {
            proxy,
            ..Policy::default()
        };
        // Not `under`: each value replaces the one before it.
        h.engine.set_policy(&policy).map_err(|e| e.to_string())?;
        for kind in ["icon", "list"] {
            let servers = [&direct, &environment, &manual];
            let before = servers.map(count);
            let host = format!("{kind}{n}.berilo.example:{port}");
            let url = format!("https://{host}/x");
            if kind == "icon" {
                super::icons::icon(h, &url)?;
            } else {
                let id = h.engine.fetch(&url, 1024, WAIT);
                let _refused = super::fetched(h, id).ok_or("no answer to the fetch")?;
            }
            let asked: Vec<usize> = (0..3).filter(|&i| count(servers[i]) > before[i]).collect();
            let tunnel = wanted == 0
                || servers[wanted]
                    .lock()
                    .is_ok_and(|s| s.iter().any(|l| l.starts_with(&format!("CONNECT {host} "))));
            if asked != [wanted] || !tunnel {
                wrong.push(format!("{label}: {kind} asked {asked:?}, not [{wanted}]"));
            }
        }
    }
    h.engine
        .set_policy(&Policy::default())
        .map_err(|e| e.to_string())?;
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "0 direct, 1 environment, 2 named: {}",
            wrong.join("; ")
        ))
    }
}

const COOKIE_FRAME: &str = "<script>\
    document.cookie = 'third=1; SameSite=None; Secure; Path=/';\
    parent.postMessage('cookie:' + (document.cookie.includes('third=1') ? 'kept' : 'none'), '*');\
    </script>";
const TOP_OF_FRAME: &str = "<script>\
    addEventListener('message', (e) => { document.title = e.data; });\
    const f = document.createElement('iframe'); f.src = 'http://localhost:' + location.search.slice(1) + '/';\
    addEventListener('DOMContentLoaded', () => document.body.append(f));\
    </script><body>";

/// A frame of another site keeps no cookie; allowed, it does. `127.0.0.1`
/// and `localhost` are two sites, both trustworthy enough for `Secure`.
pub fn third_party_cookies_follow_the_policy(h: &mut Harness) -> Result<(), String> {
    let (frame, top) = (serve(COOKIE_FRAME)?, serve(TOP_OF_FRAME)?);
    for (allowed, wanted) in [(false, "cookie:none"), (true, "cookie:kept")] {
        let policy = Policy {
            third_party_cookies: allowed,
            ..Policy::default()
        };
        under(h, policy, |h| {
            let view = h.view("galletas", &format!("http://127.0.0.1:{top}/?{frame}"))?;
            match title(h, view, "cookie:", WAIT) {
                Some(t) if t == wanted => Ok(()),
                other => Err(format!("allowed {allowed}: {other:?}")),
            }
        })?;
    }
    Ok(())
}

const FONT_PAGE: &str = "<span id=s style='font-size:4px'>berilo</span><script>\
    setInterval(() => { document.title = 'font:' + getComputedStyle(s).fontSize + ',' + s.getBoundingClientRect().height; }, 100);\
    </script>";

/// The least letter reaches a page already open.
pub fn min_font_reaches_open_views(h: &mut Harness) -> Result<(), String> {
    let port = serve(FONT_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let height = |t: Option<String>| -> f32 {
        t.and_then(|t| t.split(',').nth(1).and_then(|n| n.parse().ok()))
            .unwrap_or(0.0)
    };
    let before = title(h, view, "font:", WAIT);
    let policy = Policy {
        min_font: 14,
        ..Policy::default()
    };
    under(h, policy, |h| {
        h.spin(Duration::from_secs(1), |_, _| false);
        let after = h.titles.get(&view).cloned();
        eprintln!("  font before {before:?}, after {after:?}");
        if height(after) > height(before.clone()) + 6.0 {
            Ok(())
        } else {
            Err("the open page kept its letter".to_owned())
        }
    })
}

/// One second of a tone as a WAV, played with sound, muted, and by the
/// attribute; the title says what each did.
const AUTOPLAY_PAGE: &str = "<body><script>\
    const n = 8000, b = new DataView(new ArrayBuffer(44 + n * 4));\
    const s = (o, t) => [...t].forEach((c, i) => b.setUint8(o + i, c.charCodeAt(0)));\
    s(0, 'RIFF'); b.setUint32(4, 36 + n * 4, true); s(8, 'WAVEfmt '); b.setUint32(16, 16, true);\
    b.setUint16(20, 1, true); b.setUint16(22, 1, true); b.setUint32(24, n, true); b.setUint32(28, n * 2, true);\
    b.setUint16(32, 2, true); b.setUint16(34, 16, true); s(36, 'data'); b.setUint32(40, n * 4, true);\
    for (let i = 0; i < n * 2; i++) b.setInt16(44 + i * 2, 9000 * Math.sin(i / 3), true);\
    const src = URL.createObjectURL(new Blob([b], { type: 'audio/wav' }));\
    const v = (f) => { const v = document.createElement('video'); f(v); v.style = 'position:fixed;left:0;top:0;width:90px;height:60px'; v.src = src; document.body.append(v); return v; };\
    const go = async () => {\
      const r = (p) => p.then(() => 'yes', (e) => e.name === 'NotAllowedError' ? 'no' : e.name);\
      const loud = await r(v(() => {}).play()), muted = await r(v((v) => { v.muted = true; }).play());\
      const own = v((v) => { v.muted = true; v.autoplay = true; v.loop = true; });\
      await new Promise((d) => setTimeout(d, 700));\
      document.title = 'auto:' + [loud, muted, own.paused ? 'no' : 'yes'].join(',');\
    };\
    const inner = () => {\
      const own = v((v) => { v.muted = true; v.autoplay = true; v.loop = true; });\
      setTimeout(() => { parent.document.title = 'inner:' + (own.paused ? 'no' : 'yes'); }, 700);\
    };\
    if (location.search === '?inner') addEventListener('load', inner);\
    else if (location.search === '?outer') {\
      const f = document.createElement('iframe'); f.src = '/?inner'; document.body.append(f); void f.contentWindow.document;\
    } else { addEventListener('load', go); addEventListener('click', go); }\
    </script>";

/// Sound waits for a gesture, plays when the person says so, and with
/// "never" nothing plays, muted or not, until a click.
pub fn autoplay_follows_the_policy(h: &mut Harness) -> Result<(), String> {
    let port = serve(AUTOPLAY_PAGE)?;
    for (autoplay, wanted, clicked) in [
        (AutoplayPolicy::Muted, "auto:no,yes,yes", None),
        (AutoplayPolicy::Sound, "auto:yes,yes,yes", None),
        (
            AutoplayPolicy::Never,
            "auto:no,no,no",
            Some("auto:yes,yes,yes"),
        ),
        (AutoplayPolicy::Muted, "auto:no,yes,yes", None),
    ] {
        let policy = Policy {
            autoplay,
            ..Policy::default()
        };
        under(h, policy, |h| {
            let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
            // A `play()` that beat the script to it is paused: also a no.
            let seen = title(h, view, "auto:", WAIT).map(|t| t.replace("AbortError", "no"));
            if seen.as_deref() != Some(wanted) {
                return Err(format!("{autoplay:?}: {seen:?}, wanted {wanted}"));
            }
            if let Some(clicked) = clicked {
                click_at(h, view, 150.0, 190.0);
                if title(h, view, clicked, WAIT).is_none() {
                    return Err(format!(
                        "{autoplay:?} after a click: {:?}",
                        h.titles.get(&view)
                    ));
                }
            }
            h.engine.close(view);
            // A frame asked for its window before it loads keeps the window
            // of the empty document it had.
            if autoplay == AutoplayPolicy::Never {
                let view = h.view("trabajo", &format!("http://localhost:{port}/?outer"))?;
                let seen = title(h, view, "inner:", WAIT);
                if seen.as_deref() != Some("inner:no") {
                    return Err(format!("a frame under {autoplay:?}: {seen:?}"));
                }
                h.engine.close(view);
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// What the page's first script finds: whether `play()` is still the
/// browser's own. The address's query keeps each load's title apart.
const EARLY_PAGE: &str = "<script>\
    const open = HTMLMediaElement.prototype.play.toString().includes('[native code]');\
    document.title = 'early' + location.search + ':' + (open ? 'open' : 'blocked');\
    </script>";

/// Under "never" the block is there before a page's own first script: in a
/// new tab, and in one made before the setting changed that then goes to
/// another site.
pub fn autoplay_never_blocks_before_scripts(h: &mut Harness) -> Result<(), String> {
    let port = serve(EARLY_PAGE)?;
    let at = |host: &str, n: u32| format!("http://{host}:{port}/?{n}");
    let wants = |h: &mut Harness, view: ViewId, wanted: &str| match title(h, view, wanted, WAIT) {
        Some(_) => Ok(()),
        None => Err(format!("wanted {wanted}, saw {:?}", h.titles.get(&view))),
    };
    let older = h.view("trabajo", &at("localhost", 1))?;
    wants(h, older, "early?1:open")?;
    let never = Policy {
        autoplay: AutoplayPolicy::Never,
        ..Policy::default()
    };
    under(h, never, |h| {
        for n in 2..12 {
            let view = h.view("trabajo", &at("localhost", n))?;
            wants(h, view, &format!("early?{n}:blocked"))?;
            h.engine.close(view);
        }
        h.engine.navigate(older, &at("localhost", 12));
        wants(h, older, "early?12:blocked")?;
        h.engine.navigate(older, &at("127.0.0.1", 13));
        wants(h, older, "early?13:blocked")
    })?;
    // A renderer kept without a document through the change may block one
    // more: that document's message brings it up to date.
    h.engine.navigate(older, &at("localhost", 14));
    wants(h, older, "early?14:")?;
    h.engine.navigate(older, &at("localhost", 15));
    wants(h, older, "early?15:open")?;
    h.engine.close(older);
    Ok(())
}

const ICE_PAGE: &str = "<script>\
    const pc = new RTCPeerConnection({ iceServers: [{ urls: 'stun:127.0.0.1:' + location.search.slice(1) }] }), found = [];\
    pc.createDataChannel('x');\
    pc.onicecandidate = (e) => { if (e.candidate && e.candidate.candidate) found.push(e.candidate.type + '=' + e.candidate.address);\
      else if (!e.candidate) document.title = 'ice:' + found.join(' '); };\
    pc.createOffer().then((o) => pc.setLocalDescription(o));\
    </script>";

/// Answers every STUN binding request with the public address 203.0.113.7.
fn stun() -> Result<u16, String> {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = socket.local_addr().map_err(|e| e.to_string())?.port();
    std::thread::spawn(move || {
        let mut ask = [0u8; 1500];
        while let Ok((n, from)) = socket.recv_from(&mut ask) {
            if n < 20 || ask[..2] != [0, 1] {
                continue;
            }
            let cookie = [0x21, 0x12, 0xa4, 0x42];
            let mut answer = vec![1, 1, 0, 12];
            answer.extend_from_slice(&ask[4..20]);
            answer.extend_from_slice(&[0, 0x20, 0, 8, 0, 1, 0x4e ^ 0x21, 0x20 ^ 0x12]);
            answer.extend([203, 0, 113, 7].iter().zip(cookie).map(|(a, c)| a ^ c));
            let _ = socket.send_to(&answer, from);
        }
    });
    Ok(port)
}

/// "Public only" tells a page the public address alone, "hidden" none, and
/// "all" the machine's own too.
pub fn webrtc_addresses_follow_the_policy(h: &mut Harness) -> Result<(), String> {
    let (port, stun) = (serve(ICE_PAGE)?, stun()?);
    for (webrtc, public, own) in [
        (WebRtcPolicy::PublicOnly, true, false),
        (WebRtcPolicy::Hidden, false, false),
        (WebRtcPolicy::All, true, true),
    ] {
        let policy = Policy {
            webrtc,
            ..Policy::default()
        };
        under(h, policy, |h| {
            let view = h.view("trabajo", &format!("http://localhost:{port}/?{stun}"))?;
            let seen = title(h, view, "ice:", Duration::from_secs(20)).unwrap_or_default();
            // An address hidden behind a `.local` name is not told.
            let told = seen
                .split_whitespace()
                .any(|c| c.contains("host=") && !c.ends_with(".local"));
            if !seen.starts_with("ice:") || seen.contains("=203.0.113.7") != public || told != own {
                // Not the text: "all" holds this machine's addresses.
                let kinds: Vec<_> = seen.split('=').next().into_iter().collect();
                return Err(format!("{webrtc:?}: {kinds:?}, own address {told}"));
            }
            Ok(())
        })?;
    }
    Ok(())
}

const PRELOAD_PAGE: &str = "<title>pre</title><link rel=preconnect href='http://a.berilo.example:PORT'>\
    <script type=speculationrules>{\"prefetch\":[{\"source\":\"list\",\"urls\":[\"/spec-prefetch\"],\"eagerness\":\"immediate\"}],\
    \"prerender\":[{\"source\":\"list\",\"urls\":[\"/spec-prerender\"],\"eagerness\":\"immediate\"}]}</script>";

/// What a page's own hints fetch before a click: nothing, or with the
/// setting on the prefetch.
pub fn preload_follows_the_policy(h: &mut Harness) -> Result<(), String> {
    let (port, seen) = listen(PRELOAD_PAGE)?;
    for preload in [false, true] {
        let policy = Policy {
            preload,
            ..Policy::default()
        };
        under(h, policy, |h| {
            if let Ok(mut seen) = seen.lock() {
                seen.clear();
            }
            h.view("trabajo", &format!("http://localhost:{port}/{preload}"))?;
            h.spin(Duration::from_secs(4), |_, _| false);
            let lines = seen.lock().map(|s| s.clone()).unwrap_or_default();
            eprintln!("  preload {preload}: {lines:?}");
            let ahead = lines.iter().any(|l| l.contains("/spec-"));
            if ahead == preload {
                Ok(())
            } else {
                Err(format!("preload {preload}: {lines:?}"))
            }
        })?;
    }
    Ok(())
}

const RATE_PAGE: &str = "<body><div id=d>0</div><script>\
    let n = 0, from = performance.now(); const tick = () => { n++; d.textContent = n; const t = performance.now();\
    if (t - from >= 1000) { document.title = 'rate:' + Math.round(n * 1000 / (t - from)); n = 0; from = t; }\
    requestAnimationFrame(tick); }; tick();\
    </script>";

fn rate(h: &mut Harness, view: ViewId) -> u32 {
    h.spin(Duration::from_millis(3200), |_, _| false);
    h.titles
        .get(&view)
        .and_then(|t| t.strip_prefix("rate:")?.parse().ok())
        .unwrap_or(0)
}

/// An open view follows the frame rate; a hidden one stays asleep.
pub fn frame_rate_reaches_open_views(h: &mut Harness) -> Result<(), String> {
    let port = serve(RATE_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let normal = rate(h, view);
    let mut seen = vec![normal];
    for frame_rate in [30, 144] {
        let policy = Policy {
            frame_rate,
            ..Policy::default()
        };
        under(h, policy, |h| {
            seen.push(rate(h, view));
            Ok(())
        })?;
    }
    eprintln!("  rates at 60, 30, 144: {seen:?}");
    if seen[1] < 36 && seen[0] > 40 {
        Ok(())
    } else {
        Err(format!("rates {seen:?}"))
    }
}

/// The next stopped `http:` page of `view`: its address and whether it was
/// refused outright.
fn next_http(h: &mut Harness, view: ViewId) -> Result<(RequestId, String, bool), String> {
    match next_request(h, view, WAIT) {
        Some((id, Request::Http { url, refused })) => Ok((id, url, refused)),
        other => Err(format!("no question: {other:?}")),
    }
}

/// The public page is asked for before a byte of it is requested: typed,
/// behind a link, behind a redirect. Passed, its host loads until the view
/// leaves it.
pub fn https_only_asks(h: &mut Harness) -> Result<(), String> {
    let (web, seen) = listen("<script>document.title = 'web:' + location.pathname;</script>")?;
    let count = || seen.lock().map(|s| s.len()).unwrap_or(usize::MAX);
    let public = format!("http://web.berilo.example:{web}");
    let local = serve(LINK_PAGE)?;
    let hop = serve_redirect(format!("{public}/hop"))?;

    let view = h.view("solo", &format!("{public}/typed"))?;
    let (id, url, refused) = next_http(h, view)?;
    if refused || url != format!("{public}/typed") {
        return Err(format!("typed: {url}, refused {refused}"));
    }
    h.engine.answer(id, Answer::Deny);
    h.spin(Duration::from_secs(1), |_, _| false);
    if count() != 0 {
        return Err("a refused page was requested".to_owned());
    }

    h.engine
        .navigate(view, &format!("http://localhost:{local}/?{web}"));
    if title(h, view, "link", WAIT).is_none() {
        return Err("a local page was not let through".to_owned());
    }
    click_at(h, view, 40.0, 30.0);
    let (id, url, _) = next_http(h, view)?;
    if url != format!("{public}/link") || count() != 0 {
        return Err(format!("link: {url}, {} requests", count()));
    }
    h.engine.answer(id, Answer::Allow);
    if title(h, view, "web:/link", WAIT).is_none() {
        return Err("the passed page did not load".to_owned());
    }
    h.engine.navigate(view, &format!("{public}/again"));
    if title(h, view, "web:/again", WAIT).is_none() {
        return Err("the passed host asked again".to_owned());
    }

    // Leaving the host ends the pass; the redirect asks before its hop.
    h.engine
        .navigate(view, &format!("http://localhost:{local}/?{web}"));
    if title(h, view, "link", WAIT).is_none() {
        return Err("the local page did not load again".to_owned());
    }
    // The passed pages may still ask for their icon here; the hop must not
    // be asked for at all.
    let before = count();
    let hops = || {
        let of = |s: &Vec<String>| s.iter().filter(|r| r.contains("/hop")).count();
        seen.lock().map(|s| of(&s)).unwrap_or(usize::MAX)
    };
    h.engine.navigate(view, &format!("http://localhost:{hop}/"));
    let (id, url, _) = next_http(h, view)?;
    if url != format!("{public}/hop") || hops() != 0 {
        let late = seen.lock().map(|s| s[before.min(s.len())..].to_vec());
        return Err(format!("redirect: {url}, then asked for {late:?}"));
    }
    h.engine.answer(id, Answer::Allow);
    match title(h, view, "web:/hop", WAIT) {
        Some(_) => Ok(()),
        None => Err("the redirect did not load once passed".to_owned()),
    }
}

/// "Never" gives no way through, "allow" asks nothing.
pub fn https_only_never_and_allow(h: &mut Harness) -> Result<(), String> {
    let (web, seen) = listen("<title>web</title>")?;
    let local = serve("<title>local</title>")?;
    let public = format!("http://web.berilo.example:{web}/");
    let policy = |http| Policy {
        http,
        ..Policy::default()
    };
    under(h, policy(HttpPolicy::Never), |h| {
        let view = h.view("solo", &public)?;
        let (id, _, refused) = next_http(h, view)?;
        h.engine.answer(id, Answer::Allow);
        h.spin(Duration::from_secs(1), |_, _| false);
        if !refused || seen.lock().is_ok_and(|s| !s.is_empty()) {
            return Err(format!("never: refused {refused}, or requested"));
        }
        h.engine
            .navigate(view, &format!("http://localhost:{local}/"));
        title(h, view, "local", WAIT)
            .map(|_| ())
            .ok_or_else(|| "never: this machine was refused".to_owned())
    })?;
    under(h, policy(HttpPolicy::Allow), |h| {
        let view = h.view("solo", &public)?;
        title(h, view, "web", WAIT)
            .map(|_| ())
            .ok_or_else(|| "allow: the page did not load".to_owned())
    })
}

const LINK_PAGE: &str = "<body style='margin:0'><a id=a style='display:block;width:200px;height:60px'>x</a><script>\
    a.href = 'http://web.berilo.example:' + location.search.slice(1) + '/link'; document.title = 'link';</script>";

const ZOOM_PAGE: &str = "<script>const first = innerWidth;\
    setInterval(() => { document.title = 'wide:' + innerWidth + ',first:' + first; }, 100);</script>";

/// The normal zoom and a site's own reach open pages and new ones, a site's
/// own only that site, and Chromium keeps no list of the hosts.
pub fn zoom_follows_the_policy_and_the_site(h: &mut Harness) -> Result<(), String> {
    let port = serve(ZOOM_PAGE)?;
    let dir = h.root.join("zoom");
    let session = h.engine.data_session(&dir).map_err(|e| e.to_string())?;
    let site = h.view(
        "zoom",
        &format!("http://uno.berilo.example.localhost:{port}/"),
    )?;
    let other = h.view("zoom", &format!("http://127.0.0.1:{port}/"))?;
    let wide = |h: &mut Harness, view, width: &str, what: &str| match title(h, view, width, WAIT) {
        Some(t) => {
            eprintln!("  {what}: {t}");
            Ok(())
        }
        None => Err(format!("{what}: {:?}, not {width}", h.titles.get(&view))),
    };
    wide(h, site, "wide:320", "at 100")?;
    let policy = Policy {
        zoom: 125,
        ..Policy::default()
    };
    under(h, policy, |h| {
        wide(h, site, "wide:256", "open page at 125")?;
        let own = [("example.localhost".to_owned(), 200)].into();
        h.engine.set_zooms(&session, &own);
        wide(h, site, "wide:160", "its own 200")?;
        wide(h, other, "wide:256", "another site keeps 125")?;
        let fresh = h.view(
            "zoom",
            &format!("http://dos.berilo.example.localhost:{port}/"),
        )?;
        wide(h, fresh, "wide:160", "a new page of the site")?;
        h.engine.set_zooms(&session, &Default::default());
        wide(h, site, "wide:256", "back to the normal one")
    })?;
    // Past Chromium's own ten seconds between writes.
    h.spin(Duration::from_secs(12), |_, _| false);
    let kept = std::fs::read_to_string(dir.join("Preferences")).unwrap_or_default();
    if kept.is_empty() {
        return Err("the profile wrote no preferences: nothing proved".to_owned());
    }
    match kept.find("per_host_zoom_levels") {
        Some(at)
            if kept[at..]
                .chars()
                .take(200)
                .collect::<String>()
                .contains("example") =>
        {
            Err("Chromium kept the zoomed hosts".to_owned())
        }
        _ => Ok(()),
    }
}

fn next_phishing(h: &mut Harness, view: ViewId) -> Result<RequestId, String> {
    match next_request(h, view, WAIT) {
        Some((id, Request::Phishing { .. })) => Ok(id),
        other => Err(format!("got {other:?}")),
    }
}

/// Blocked, an answer lets nothing through, nor does a pass given before;
/// off, the page loads without asking and other sites' frames stay out.
pub fn phishing_setting(h: &mut Harness) -> Result<(), String> {
    let port = serve("<script>document.title = 'listed:' + location.search;</script>")?;
    let listed = |n: u32| format!("http://localhost:{port}/phish/?{n}");
    let policy = |phishing| Policy {
        phishing,
        ..Policy::default()
    };
    let view = h.view("trabajo", &listed(1))?;
    let id = next_phishing(h, view)?;
    h.engine.answer(id, Answer::Allow);
    title(h, view, "listed:?1", WAIT).ok_or("the pass did not load the page")?;
    under(h, policy(PhishingPolicy::Block), |h| {
        h.engine.navigate(view, &listed(2));
        let id = next_phishing(h, view)?;
        h.engine.answer(id, Answer::Allow);
        match title(h, view, "listed:?2", Duration::from_secs(2)) {
            None => Ok(()),
            Some(_) => Err("a blocked page loaded".to_owned()),
        }
    })?;
    under(h, policy(PhishingPolicy::Off), |h| {
        let view = h.view("trabajo", &listed(3))?;
        title(h, view, "listed:?3", WAIT).ok_or("asked with the setting off")?;
        // A listed frame inside another site is still cancelled.
        let inner = serve("<script>top.postMessage(1, '*')</script>")?;
        let outer = serve(FRAME_PHISH)?;
        h.engine
            .navigate(view, &format!("http://localhost:{outer}/?{inner}"));
        let cancelled = h.spin(WAIT, |_, events| {
            events
                .iter()
                .any(|e| matches!(e, EngineEvent::FrameBlocked { view: v, .. } if *v == view))
        });
        cancelled
            .then_some(())
            .ok_or_else(|| "a listed frame of another site loaded".to_owned())
    })
}
