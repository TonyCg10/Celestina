//! The vault's site icons (BER-19, "Site icons"): the engine's fetch sends no cookie and no credentials, follows no redirect to another origin, drops more than 64 KiB and hands back a bitmap a renderer decoded.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::Duration,
};

use berilo_engine::{EngineEvent, FetchId};

use super::{title, Harness};

/// An opaque red 2 × 2 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x06, 0x00, 0x00, 0x00, 0x72, 0xb6, 0x0d,
    0x24, 0x00, 0x00, 0x00, 0x11, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x84, 0x19, 0x60, 0x0c, 0x00, 0x47, 0xca, 0x07, 0xf9, 0x67, 0x59, 0x6e, 0xb7, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

type Seen = Arc<Mutex<Vec<String>>>;

/// A loopback server answering by path: `/page` sets a cookie from a page,
/// `/icon.png` is an icon that also sets one, `/big` is the icon padded past
/// the cap, `/hop` redirects to `/icon.png` and `/away` to `elsewhere`. It
/// keeps every request's head.
fn serve_icons(elsewhere: String) -> Result<(u16, Seen), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let seen = Seen::default();
    let kept = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buffer = [0u8; 4096];
            let n = stream.read(&mut buffer).unwrap_or(0);
            let head = String::from_utf8_lossy(&buffer[..n]).into_owned();
            let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
            if let Ok(mut kept) = kept.lock() {
                kept.push(head);
            }
            let cookie = "Set-Cookie: seen=1; Path=/; Max-Age=600\r\n";
            let (status, extra, body) = match path.as_str() {
                "/page" => (
                    "200 OK",
                    format!("Content-Type: text/html\r\n{cookie}"),
                    b"<title>page:set</title>".to_vec(),
                ),
                "/hop" => (
                    "302 Found",
                    "Location: /icon.png\r\n".to_owned(),
                    Vec::new(),
                ),
                "/away" => (
                    "302 Found",
                    format!("Location: {elsewhere}\r\n"),
                    Vec::new(),
                ),
                "/big" => {
                    let mut body = PNG.to_vec();
                    body.resize(64 * 1024 + 1, 0);
                    ("200 OK", "Content-Type: image/png\r\n".to_owned(), body)
                }
                _ => (
                    "200 OK",
                    format!("Content-Type: image/png\r\n{cookie}"),
                    PNG.to_vec(),
                ),
            };
            let reply = format!(
                "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    Ok((port, seen))
}

type Picture = Option<(Vec<u8>, (u32, u32))>;

pub fn icon(h: &mut Harness, url: &str) -> Result<Picture, String> {
    let id: FetchId = h.engine.fetch_icon(url);
    let mut found = None;
    h.spin(Duration::from_secs(15), |_, events| {
        found = events.iter().find_map(|e| match e {
            EngineEvent::Icon { id: got, picture } if *got == id => Some(picture.clone()),
            _ => None,
        });
        found.is_some()
    });
    found.ok_or_else(|| format!("no answer for {url}"))
}

fn requests(seen: &Seen) -> Vec<String> {
    seen.lock().map(|s| s.clone()).unwrap_or_default()
}

pub fn site_icons_are_fetched_bare_and_bounded(h: &mut Harness) -> Result<(), String> {
    let (other, other_seen) = serve_icons(String::new())?;
    let (port, seen) = serve_icons(format!("http://127.0.0.1:{other}/icon.png"))?;
    let base = format!("http://127.0.0.1:{port}");
    // A page of the profile holds a cookie of the icon's host.
    let view = h.view("trabajo", &format!("{base}/page"))?;
    if title(h, view, "page:", Duration::from_secs(10)).is_none() {
        return Err("the cookie page did not load".to_owned());
    }
    let before = requests(&seen).len();
    for path in ["/icon.png", "/icon.png", "/hop"] {
        match icon(h, &format!("{base}{path}"))? {
            Some((rgba, (2, 2))) if rgba.starts_with(&[0xff, 0, 0, 0xff]) => {}
            other => return Err(format!("{path} gave {:?}", other.map(|p| p.1))),
        }
    }
    if icon(h, &format!("{base}/away"))?.is_some() {
        return Err("a redirect to another origin gave a picture".to_owned());
    }
    if !requests(&other_seen).is_empty() {
        return Err("a redirect to another origin was followed".to_owned());
    }
    if icon(h, &format!("{base}/big"))?.is_some() {
        return Err("an icon past the cap gave a picture".to_owned());
    }
    // The page's own favicon request may still arrive: it is not Berilo's.
    let asked: Vec<String> = requests(&seen)
        .split_off(before)
        .into_iter()
        .filter(|head| !head.starts_with("GET /favicon.ico "))
        .collect();
    if asked.len() != 6 {
        let lines: Vec<&str> = asked.iter().filter_map(|h| h.lines().next()).collect();
        return Err(format!("6 requests wanted: {lines:?}"));
    }
    let told = asked.iter().find(|head| {
        let head = head.to_ascii_lowercase();
        head.contains("\ncookie:") || head.contains("\nauthorization:")
    });
    match told {
        None => Ok(()),
        Some(head) => Err(format!("an icon request carried credentials: {head}")),
    }
}
