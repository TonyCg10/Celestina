//! The Assuan subset `rbw` speaks to a pinentry (threat model 7.3): the
//! settings answer `OK`, one `GETPIN` per process, `BYE` ends, anything
//! else is an error; long lines and long sessions end the process.

use std::io::{self, Write};

use crate::prompt::{Fault, Kind, Prompt};

pub const MAX_LINE: usize = 1000;
pub const MAX_COMMANDS: usize = 16;
pub const ERR_CANCELLED: &str = "ERR 83886179 Operation cancelled\n";
/// `GPG_ERR_NOT_CONFIRMED`, what a stock pinentry answers for its third
/// button: here, the person wants the master password instead.
pub const ERR_USE_MASTER: &str = "ERR 83886194 Not confirmed\n";
pub const ERR_UNKNOWN: &str = "ERR 536871187 Unknown IPC command\n";

/// What to do with one line.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Reply(&'static str),
    /// Ask for the secret with this prompt, then `write_pin` or cancel.
    GetPin(Prompt),
    /// `BYE`: answer `OK` and exit.
    Bye,
    /// Too long, too many, or a second `GETPIN`: exit without answering.
    End,
}

#[derive(Default)]
pub struct Session {
    prompt: Prompt,
    commands: usize,
    asked: bool,
}

impl Session {
    pub fn line(&mut self, line: &[u8]) -> Step {
        self.commands += 1;
        if line.len() > MAX_LINE || self.commands > MAX_COMMANDS {
            return Step::End;
        }
        let Ok(text) = std::str::from_utf8(line) else {
            return Step::Reply(ERR_UNKNOWN);
        };
        let text = text.strip_suffix('\n').unwrap_or(text);
        let (command, arg) = text.split_once(' ').unwrap_or((text, ""));
        match command {
            "SETPROMPT" => {
                self.prompt.kind = Some(Kind::of(arg));
                Step::Reply("OK\n")
            }
            "SETERROR" => {
                self.prompt.fault = Some(Fault::of(arg));
                Step::Reply("OK\n")
            }
            "SETTITLE" | "SETDESC" | "SETOK" | "SETCANCEL" | "OPTION" => Step::Reply("OK\n"),
            "GETPIN" if self.asked => Step::End,
            "GETPIN" => {
                self.asked = true;
                Step::GetPin(self.prompt.clone())
            }
            "BYE" => Step::Bye,
            _ => Step::Reply(ERR_UNKNOWN),
        }
    }
}

/// Percent-encodes what passes through for a `D` line: `%`, CR and LF.
struct Escaped<'a, W: Write>(&'a mut W);

impl<W: Write> Write for Escaped<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        for &b in buf {
            match b {
                b'%' => self.0.write_all(b"%25")?,
                b'\r' => self.0.write_all(b"%0D")?,
                b'\n' => self.0.write_all(b"%0A")?,
                _ => self.0.write_all(&[b])?,
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// `D <secret>` then `OK`, the secret encoded on its way through.
pub fn write_pin(
    out: &mut impl Write,
    write_secret: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    out.write_all(b"D ")?;
    write_secret(&mut Escaped(out))?;
    out.write_all(b"\nOK\n")?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(lines: &[&str], pin: Option<&str>) -> (Vec<u8>, bool) {
        let mut s = Session::default();
        let mut out = Vec::new();
        for line in lines {
            match s.line(line.as_bytes()) {
                Step::Reply(r) => out.extend_from_slice(r.as_bytes()),
                Step::GetPin(_) => match pin {
                    Some(p) => {
                        let _ = write_pin(&mut out, |w| w.write_all(p.as_bytes()));
                    }
                    None => out.extend_from_slice(ERR_CANCELLED.as_bytes()),
                },
                Step::Bye => {
                    out.extend_from_slice(b"OK\n");
                    return (out, true);
                }
                Step::End => return (out, false),
            }
        }
        (out, true)
    }

    #[test]
    fn assuan_getpin_roundtrip() {
        let (out, _) = run(
            &[
                "SETTITLE rbw\n",
                "SETPROMPT Master Password\n",
                "SETDESC Unlock\n",
                "GETPIN\n",
                "BYE\n",
            ],
            Some("hunter2"),
        );
        assert_eq!(out, b"OK\nOK\nOK\nD hunter2\nOK\nOK\n");
    }

    #[test]
    fn percent_encoding_escapes() {
        let mut out = Vec::new();
        assert!(write_pin(&mut out, |w| w.write_all(b"a%b\nc\rd")).is_ok());
        assert_eq!(out, b"D a%25b%0Ac%0Dd\nOK\n");
    }

    #[test]
    fn cancel_returns_error() {
        let (out, _) = run(&["GETPIN\n"], None);
        assert_eq!(out, ERR_CANCELLED.as_bytes());
    }

    #[test]
    fn injected_assuan_line_is_refused() {
        let (out, _) = run(
            &["SETDESC x\n", "INQUIRE PASSPHRASE\n", "GETINFO pid\n"],
            None,
        );
        assert_eq!(
            out,
            [
                b"OK\n".as_slice(),
                ERR_UNKNOWN.as_bytes(),
                ERR_UNKNOWN.as_bytes()
            ]
            .concat()
        );
        let long = format!("SETDESC {}\n", "x".repeat(MAX_LINE));
        assert_eq!(Session::default().line(long.as_bytes()), Step::End);
        let mut s = Session::default();
        for _ in 0..MAX_COMMANDS {
            assert_eq!(s.line(b"OPTION x\n"), Step::Reply("OK\n"));
        }
        assert_eq!(s.line(b"OPTION x\n"), Step::End);
    }

    #[test]
    fn second_getpin_refused() {
        let mut s = Session::default();
        assert!(matches!(s.line(b"GETPIN\n"), Step::GetPin(_)));
        assert_eq!(s.line(b"GETPIN\n"), Step::End);
    }
}
