//! The harness's local test servers: each connection is answered on its own thread, so a socket Chromium opens and leaves idle blocks no request.

use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

use super::{icons, policy, serve, serve_raw, serve_redirect, Harness};

/// Answers every connection of `listener` on a thread of its own. Chromium
/// may connect ahead of a request and send nothing for as long as it likes.
pub fn accept_each(listener: TcpListener, answer: impl Fn(TcpStream) + Clone + Send + 'static) {
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let answer = answer.clone();
            std::thread::spawn(move || answer(stream));
        }
    });
}

/// The status line `port` answers while another connection to it sends nothing.
fn beside_an_idle_one(port: u16) -> Result<String, String> {
    let _idle = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let mut asking = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    asking
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    asking
        .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        .map_err(|e| e.to_string())?;
    let mut status = [0u8; 8];
    asking
        .read_exact(&mut status)
        .map_err(|e| format!("no answer: {e}"))?;
    Ok(String::from_utf8_lossy(&status).into_owned())
}

pub fn an_idle_connection_blocks_no_test_server(_: &mut Harness) -> Result<(), String> {
    for (name, port) in [
        ("serve", serve("")?),
        ("serve_raw", serve_raw("Content-Type: text/html", "")?),
        ("serve_redirect", serve_redirect("/".to_owned())?),
        ("policy::listen", policy::listen("")?.0),
        ("icons::serve_icons", icons::serve_icons(String::new())?.0),
    ] {
        let status = beside_an_idle_one(port).map_err(|e| format!("{name}: {e}"))?;
        if status != "HTTP/1.1" {
            return Err(format!("{name}: {status}"));
        }
    }
    Ok(())
}
