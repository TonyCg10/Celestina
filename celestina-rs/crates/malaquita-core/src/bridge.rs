//! The AUR bridge: the Unix socket `paru-sudo` talks to, the peer check that
//! admits only paru's descendants, and the loop that turns a sudo call into a
//! session-helper operation.

use std::fs;
use std::io::{self, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use celestina_core::user_socket::{read_line_bounded, strip, LineRead};
use celestina_core::xdg::ensure_private_dir;
use malaquita_proto::paru::{parse_sudo_argv, BridgeLine, BridgeRequest, SessionOp};
use malaquita_proto::{Event, Outcome};

/// The longest request line `paru-sudo` may send.
const MAX_REQUEST_LINE: usize = 256 * 1024;

/// How many parents the ancestry walk follows before it gives up.
const MAX_HOPS: usize = 64;

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// What happened to one incoming connection.
#[derive(Debug)]
pub enum Peer {
    /// The caller descends from the root process: serve it.
    Allowed(UnixStream),
    /// Anything else; `pid` is what the kernel reported.
    Refused { pid: u32, reason: String },
}

/// The socket of one AUR operation.
#[derive(Debug)]
pub struct Bridge {
    listener: UnixListener,
    path: PathBuf,
}

impl Bridge {
    /// Creates `<runtime_dir>/malaquita/` (0700) and a fresh socket in it (0600).
    ///
    /// # Errors
    /// The directory or socket could not be created.
    pub fn open(runtime_dir: &Path) -> io::Result<Self> {
        let dir = runtime_dir.join("malaquita");
        ensure_private_dir(&dir).map_err(|error| io::Error::other(error.to_string()))?;
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("bridge-{}-{n}.sock", std::process::id()));
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        Ok(Self { listener, path })
    }

    /// The path `paru-sudo` finds in `MALAQUITA_BRIDGE`.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Accepts one connection and admits it only when its process descends
    /// from `root_pid` (the paru child) and runs as this user. `parent_of`
    /// reads a process's parent; production uses [`proc_parent`].
    ///
    /// # Errors
    /// `accept` or the credentials call failed.
    pub fn accept_from(
        &self,
        root_pid: u32,
        parent_of: &dyn Fn(u32) -> Option<u32>,
    ) -> io::Result<Peer> {
        let (stream, _) = self.listener.accept()?;
        self.judge(stream, root_pid, parent_of)
    }

    /// Like [`Bridge::accept_from`] but returns `None` at once when nobody
    /// is connecting, so one loop can also watch paru.
    ///
    /// # Errors
    /// `accept` or the credentials call failed.
    pub fn accept_nonblocking(
        &self,
        root_pid: u32,
        parent_of: &dyn Fn(u32) -> Option<u32>,
    ) -> io::Result<Option<Peer>> {
        self.listener.set_nonblocking(true)?;
        let accepted = self.listener.accept();
        self.listener.set_nonblocking(false)?;
        match accepted {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                self.judge(stream, root_pid, parent_of).map(Some)
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn judge(
        &self,
        stream: UnixStream,
        root_pid: u32,
        parent_of: &dyn Fn(u32) -> Option<u32>,
    ) -> io::Result<Peer> {
        let cred = rustix::net::sockopt::socket_peercred(&stream)?;
        let pid = cred.pid.as_raw_nonzero().get().unsigned_abs();
        if cred.uid != rustix::process::getuid() {
            return Ok(Peer::Refused {
                pid,
                reason: "other user".to_owned(),
            });
        }
        if descends_from(pid, root_pid, parent_of) {
            Ok(Peer::Allowed(stream))
        } else {
            Ok(Peer::Refused {
                pid,
                reason: "not a descendant of the paru process".to_owned(),
            })
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Whether `pid` is `root` or has it among its ancestors.
#[must_use]
pub fn descends_from(pid: u32, root: u32, parent_of: &dyn Fn(u32) -> Option<u32>) -> bool {
    let mut current = pid;
    for _ in 0..MAX_HOPS {
        if current == root {
            return true;
        }
        match parent_of(current) {
            Some(parent) if parent > 1 => current = parent,
            _ => return false,
        }
    }
    false
}

/// A process's parent from `<proc_root>/<pid>/stat` (field 4; the command
/// name in parentheses may hold spaces, so the line is cut at the last `)`).
#[must_use]
pub fn proc_parent(proc_root: &Path, pid: u32) -> Option<u32> {
    let stat = fs::read_to_string(proc_root.join(pid.to_string()).join("stat")).ok()?;
    let after = &stat[stat.rfind(')')? + 1..];
    after.split_whitespace().nth(1)?.parse().ok()
}

/// What performs a session operation: the session helper's stdin and stdout
/// in production, a fake in tests.
pub trait SessionLink {
    /// Runs `op`, passing every non-result event to `on_event`, and returns
    /// how it ended.
    fn perform(&mut self, op: &SessionOp, on_event: &mut dyn FnMut(&Event)) -> Outcome;
}

/// Serves one admitted connection: reads its argv, maps it to a
/// [`SessionOp`], performs it and writes the status back for paru.
///
/// # Errors
/// The connection broke.
pub fn serve(
    stream: UnixStream,
    link: &mut dyn SessionLink,
    on_event: &mut dyn FnMut(&Event),
) -> io::Result<Option<SessionOp>> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    let mut line = Vec::new();
    let request = match read_line_bounded(&mut reader, &mut line, MAX_REQUEST_LINE)? {
        LineRead::Line => serde_json::from_slice::<BridgeRequest>(strip(&line)).ok(),
        _ => None,
    };
    let Some(request) = request else {
        send(
            &mut writer,
            &BridgeLine::Stderr {
                text: "malaquita: unreadable request".to_owned(),
            },
        )?;
        send(&mut writer, &BridgeLine::Exit { code: 1 })?;
        return Ok(None);
    };
    let op = match parse_sudo_argv(&request.argv) {
        Ok(op) => op,
        Err(refused) => {
            send(
                &mut writer,
                &BridgeLine::Stderr {
                    text: format!("malaquita: refused: {refused}"),
                },
            )?;
            send(&mut writer, &BridgeLine::Exit { code: 1 })?;
            return Ok(None);
        }
    };
    let outcome = link.perform(&op, on_event);
    let code = if outcome == Outcome::Done {
        0
    } else {
        send(
            &mut writer,
            &BridgeLine::Stderr {
                text: format!("malaquita: {outcome:?}"),
            },
        )?;
        1
    };
    send(&mut writer, &BridgeLine::Exit { code })?;
    Ok(Some(op))
}

fn send(writer: &mut UnixStream, line: &BridgeLine) -> io::Result<()> {
    let mut text = serde_json::to_string(line).map_err(io::Error::other)?;
    text.push('\n');
    writer.write_all(text.as_bytes())
}

/// Reads `BridgeLine`s from a stream until `Exit`; a test helper for the
/// client side.
#[cfg(test)]
fn read_lines(stream: UnixStream) -> Vec<BridgeLine> {
    use std::io::BufRead;
    BufReader::new(stream)
        .lines()
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_str(&l).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::thread;

    use super::*;

    fn runtime() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mal-bridge-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("mode");
        dir
    }

    struct Fake(Vec<SessionOp>, Outcome);
    impl SessionLink for Fake {
        fn perform(&mut self, op: &SessionOp, _: &mut dyn FnMut(&Event)) -> Outcome {
            self.0.push(op.clone());
            self.1.clone()
        }
    }

    fn ask(path: &Path, argv: &[&str]) -> UnixStream {
        let mut stream = UnixStream::connect(path).expect("connect");
        let request = BridgeRequest {
            argv: argv.iter().map(|s| (*s).to_owned()).collect(),
        };
        // A refused peer is hung up on, so the write may find the pipe closed.
        let _ = writeln!(stream, "{}", serde_json::to_string(&request).expect("json"));
        stream
    }

    #[test]
    fn bridge_refuses_a_stranger() {
        let dir = runtime();
        let bridge = Bridge::open(&dir).expect("open");
        let path = bridge.path().to_owned();
        let client = thread::spawn(move || {
            let _ = ask(&path, &["pacman", "--upgrade", "/a.pkg.tar.zst"]);
        });
        // The caller is this very process; the "paru" root is another pid.
        let peer = bridge.accept_from(999_999, &|_| None).expect("accept");
        client.join().expect("join");
        assert!(matches!(peer, Peer::Refused { .. }), "{peer:?}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn bridge_accepts_a_grandchild_of_paru() {
        let me = std::process::id();
        let tree: HashMap<u32, u32> = HashMap::from([(me, 5000), (5000, 4000), (4000, 3000)]);
        let parent = move |pid: u32| tree.get(&pid).copied();
        let dir = runtime();
        let bridge = Bridge::open(&dir).expect("open");
        let path = bridge.path().to_owned();
        let client = thread::spawn(move || {
            let stream = ask(
                &path,
                &["pacman", "--upgrade", "--noconfirm", "--", "/a.pkg.tar.zst"],
            );
            read_lines(stream)
        });
        let Peer::Allowed(stream) = bridge.accept_from(4000, &parent).expect("accept") else {
            panic!("a grandchild of paru must be admitted");
        };
        let mut link = Fake(vec![], Outcome::Done);
        let op = serve(stream, &mut link, &mut |_| {}).expect("serve");
        assert!(matches!(op, Some(SessionOp::InstallFiles { .. })));
        assert_eq!(
            client.join().expect("join"),
            vec![BridgeLine::Exit { code: 0 }]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_refused_shape_never_reaches_the_session() {
        let dir = runtime();
        let bridge = Bridge::open(&dir).expect("open");
        let path = bridge.path().to_owned();
        let client = thread::spawn(move || read_lines(ask(&path, &["pacman", "-Syu"])));
        let Peer::Allowed(stream) = bridge
            .accept_from(std::process::id(), &|_| None)
            .expect("accept")
        else {
            panic!("admitted");
        };
        let mut link = Fake(vec![], Outcome::Done);
        assert!(serve(stream, &mut link, &mut |_| {})
            .expect("serve")
            .is_none());
        assert!(link.0.is_empty());
        let lines = client.join().expect("join");
        assert_eq!(lines.last(), Some(&BridgeLine::Exit { code: 1 }));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn ancestry_stops_at_init_and_at_loops() {
        assert!(!descends_from(10, 4000, &|p| (p == 10).then_some(1)));
        assert!(!descends_from(10, 4000, &|p| Some(if p == 10 {
            11
        } else {
            10
        })));
        assert!(descends_from(4000, 4000, &|_| None));
    }

    #[test]
    fn proc_parent_reads_a_name_with_spaces() {
        let dir = runtime();
        fs::create_dir_all(dir.join("42")).expect("dir");
        fs::write(dir.join("42/stat"), "42 (a b) c) S 4000 1 1 0").expect("stat");
        assert_eq!(proc_parent(&dir, 42), Some(4000));
        assert_eq!(proc_parent(&dir, 43), None);
        let _ = fs::remove_dir_all(dir);
    }
}
