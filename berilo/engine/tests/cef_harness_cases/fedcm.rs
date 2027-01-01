//! FedCM ("sign in with …") and digital credentials: off. Their dialogs need a
//! Chrome window, which a windowless view lacks, and took the browser down.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use super::{click_at, serve, servers::accept_each, title, Harness};

const PAGE: &str = "<script>\
    navigator.credentials.get({ identity: { providers: [{\
      configURL: location.origin + '/config.json', clientId: 'rp', nonce: 'n' }] } })\
    .then(() => { document.title = 'fedcm:answered'; }, (e) => { document.title = 'fedcm:' + e.name; });\
    </script>";

/// A relying party that is its own identity provider, with one account: enough
/// for the engine to reach its chooser. The flag records that the provider
/// was asked for anything.
fn serve_provider() -> Result<(u16, Arc<AtomicBool>), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let asked = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&asked);
    accept_each(listener, move |mut stream| {
        let mut request = [0u8; 4096];
        let read = stream.read(&mut request).unwrap_or(0);
        let text = String::from_utf8_lossy(&request[..read]);
        let path = text.split_whitespace().nth(1).unwrap_or("/");
        let (kind, body) = match path {
            "/.well-known/web-identity" => (
                "application/json",
                format!(r#"{{"provider_urls":["http://localhost:{port}/config.json"]}}"#),
            ),
            "/config.json" => (
                "application/json",
                r#"{"accounts_endpoint":"/accounts","id_assertion_endpoint":"/token","login_url":"/"}"#
                    .to_owned(),
            ),
            "/accounts" => (
                "application/json",
                r#"{"accounts":[{"id":"1","name":"Test","email":"test@example.test"}]}"#
                    .to_owned(),
            ),
            _ => ("text/html", PAGE.to_owned()),
        };
        if matches!(path, "/config.json" | "/accounts") {
            seen.store(true, Ordering::Release);
        }
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(reply.as_bytes());
    });
    Ok((port, asked))
}

pub fn fedcm_asks_no_provider(h: &mut Harness) -> Result<(), String> {
    let (port, asked) = serve_provider()?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    // Long enough for the provider's answers and the chooser to follow them.
    let outcome = title(h, view, "fedcm:", Duration::from_secs(5));
    if asked.load(Ordering::Acquire) {
        return Err(format!("the provider was asked; the page saw {outcome:?}"));
    }
    match outcome.as_deref() {
        Some("fedcm:NotSupportedError") => Ok(()),
        other => Err(format!("the page saw {other:?}")),
    }
}

/// Digital credentials ask for a click first, so the page waits for one.
const DIGITAL_PAGE: &str = "<body style=margin:0><button style='width:100vw;height:100vh'>go</button><script>\
    onclick = () => navigator.credentials.get({ digital: { requests: [\
      { protocol: 'openid4vp-v1-unsigned', data: {} }] } })\
    .then(() => { document.title = 'digital:answered'; }, (e) => { document.title = 'digital:' + e.name; });\
    document.title = 'ready';\
    </script>";

pub fn digital_credentials_open_no_dialog(h: &mut Harness) -> Result<(), String> {
    let port = serve(DIGITAL_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("the page did not load")?;
    // The first frames must be out for the click to reach the page.
    h.spin(Duration::from_millis(500), |_, _| false);
    click_at(h, view, 40.0, 40.0);
    match title(h, view, "digital:", Duration::from_secs(5)).as_deref() {
        Some("digital:NotSupportedError") => Ok(()),
        other => Err(format!("the page saw {other:?}")),
    }
}
