//! `paru-sudo`: the unprivileged shim paru runs as its `--sudo`. It holds no
//! privilege: it forwards its argv to the window over the socket named by
//! `MALAQUITA_BRIDGE`, prints what comes back and exits with the status the
//! window relays.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;

use malaquita_proto::paru::{BridgeLine, BridgeRequest};

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1)),
        Err(message) => {
            eprintln!("paru-sudo: {message}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<i32, String> {
    let socket = std::env::var_os("MALAQUITA_BRIDGE").ok_or("MALAQUITA_BRIDGE is not set")?;
    let mut stream = UnixStream::connect(&socket)
        .map_err(|error| format!("cannot reach the window: {error}"))?;
    let request = BridgeRequest {
        argv: std::env::args().skip(1).collect(),
    };
    let mut line = serde_json::to_string(&request).map_err(|error| error.to_string())?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|error| error.to_string())?;
    for reply in BufReader::new(stream).lines() {
        let reply = reply.map_err(|error| error.to_string())?;
        match serde_json::from_str::<BridgeLine>(&reply).map_err(|error| error.to_string())? {
            BridgeLine::Stdout { text } => println!("{text}"),
            BridgeLine::Stderr { text } => eprintln!("{text}"),
            BridgeLine::Exit { code } => return Ok(code),
        }
    }
    Err("the window closed the bridge before the operation ended".to_owned())
}
