//! `berilo-pinentry`: `rbw-agent`'s pinentry for Berilo's vault (threat
//! model 7.3). It prompts only when the running Berilo says its nonce may.

mod assuan;
mod copy;
mod dialog;
mod prompt;

use std::{
    io::{self, BufRead, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

use berilo_core::instance::{socket_path, Reply, Request, MAX_LINE};

use assuan::{Session, Step, ERR_CANCELLED, ERR_USE_MASTER};
use dialog::{Answer, Choice, Dialog, Msg};

/// No core file and no ptrace by other processes of the user.
fn harden() {
    use rustix::process::{set_dumpable_behavior, setrlimit, DumpableBehavior, Resource, Rlimit};
    let _ = setrlimit(
        Resource::Core,
        Rlimit {
            current: Some(0),
            maximum: Some(0),
        },
    );
    let _ = set_dumpable_behavior(DumpableBehavior::NotDumpable);
}

/// Asks the running Berilo whether this nonce may prompt: its vault's email.
fn allowed(nonce: &str) -> Option<String> {
    if nonce.is_empty() {
        return None;
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    let stream = UnixStream::connect(socket_path(&runtime)).ok()?;
    let uid = rustix::process::getuid().as_raw();
    if rustix::net::sockopt::socket_peercred(&stream)
        .ok()?
        .uid
        .as_raw()
        != uid
    {
        return None;
    }
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok()?;
    (&stream)
        .write_all(Request::Pin(nonce.to_owned()).line().as_bytes())
        .ok()?;
    let mut line = String::new();
    io::BufReader::new((&stream).take(MAX_LINE as u64))
        .read_line(&mut line)
        .ok()?;
    match Reply::parse(&line)? {
        Reply::Yes(email) => Some(email),
        _ => None,
    }
}

fn ask(prompt: prompt::Prompt, email: String) -> Option<Choice> {
    let answer = Answer::default();
    let options = Dialog::options(&prompt);
    let dialog = Dialog::new(prompt, email, None, answer.clone());
    celestina_app::run(dialog, options, |sender| {
        let _ = sender.send(Msg::Start(sender.clone()));
    })
    .ok()?;
    let taken = answer.lock().ok().and_then(|mut a| a.take());
    taken
}

fn main() -> ExitCode {
    harden();
    // `--timeout`, `--ttyname`, `--display`, `--no-global-grab`: accepted
    // and ignored.
    let nonce = std::env::var("PINENTRY_USER_DATA").unwrap_or_default();
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    if out.write_all(b"OK\n").and_then(|()| out.flush()).is_err() {
        return ExitCode::FAILURE;
    }
    let mut session = Session::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut input)
            .take(assuan::MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) | Err(_) => return ExitCode::SUCCESS,
            Ok(_) => {}
        }
        let written = match session.line(&line) {
            Step::Reply(reply) => out.write_all(reply.as_bytes()),
            Step::GetPin(prompt) => match allowed(&nonce).and_then(|email| ask(prompt, email)) {
                Some(Choice::Pin(secret)) => {
                    assuan::write_pin(&mut out, |mut w| secret.write_to(&mut w))
                }
                Some(Choice::UseMaster) => out.write_all(ERR_USE_MASTER.as_bytes()),
                None => out.write_all(ERR_CANCELLED.as_bytes()),
            },
            Step::Bye => {
                let _ = out.write_all(b"OK\n").and_then(|()| out.flush());
                return ExitCode::SUCCESS;
            }
            Step::End => return ExitCode::FAILURE,
        };
        if written.and_then(|()| out.flush()).is_err() {
            return ExitCode::FAILURE;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unexpected_prompt_is_refused() {
        // No nonce, or one Berilo never allowed: no dialog, a cancel.
        assert_eq!(super::allowed(""), None);
        assert_eq!(super::allowed("0123456789abcdef0123456789abcdef"), None);
    }
}
