//! The running Berilo's end of the single-instance channel: hands a second
//! launch's addresses to the first, and answers `berilo-pinentry`'s nonce
//! questions (threat model 7.3). Peers must be our own user.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use berilo_core::instance::{socket_path, Reply, Request, MAX_LINE};

const IO_TIMEOUT: Duration = Duration::from_secs(2);

/// Nonces allowed to prompt, each with the vault's email. A nonce answers
/// yes for as long as its [`Allowed`] lives (the `rbw` child's run, which may
/// show several prompts: a retry, two-factor, a registration's two fields),
/// and never after.
#[derive(Clone, Default)]
pub struct Nonces(Arc<Mutex<HashMap<String, String>>>);

/// Allows its nonce while held (the `rbw` child's lifetime).
pub struct Allowed {
    nonces: Nonces,
    nonce: String,
}

impl Drop for Allowed {
    fn drop(&mut self) {
        if let Ok(mut map) = self.nonces.0.lock() {
            map.remove(&self.nonce);
        }
    }
}

impl Nonces {
    pub fn allow(&self, nonce: &str, email: &str) -> Allowed {
        if let Ok(mut map) = self.0.lock() {
            map.insert(nonce.to_owned(), email.to_owned());
        }
        Allowed {
            nonces: self.clone(),
            nonce: nonce.to_owned(),
        }
    }

    /// The email when the nonce is allowed now.
    pub fn allowed(&self, nonce: &str) -> Option<String> {
        self.0.lock().ok().and_then(|map| map.get(nonce).cloned())
    }
}

fn private_dir(runtime: &Path) -> std::io::Result<PathBuf> {
    let dir = runtime.join(berilo_core::instance::DIR);
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .or_else(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Ok(())
            } else {
                Err(e)
            }
        })?;
    let meta = std::fs::symlink_metadata(&dir)?;
    let uid = rustix::process::getuid().as_raw();
    if !meta.is_dir() || meta.uid() != uid || meta.permissions().mode() & 0o077 != 0 {
        return Err(std::io::Error::other("instance folder is not ours alone"));
    }
    Ok(dir)
}

fn same_user(stream: &UnixStream) -> bool {
    rustix::net::sockopt::socket_peercred(stream)
        .is_ok_and(|cred| cred.uid.as_raw() == rustix::process::getuid().as_raw())
}

fn read_line(stream: &UnixStream) -> Option<String> {
    let mut line = String::new();
    BufReader::new(stream.take(MAX_LINE as u64))
        .read_line(&mut line)
        .ok()?;
    line.ends_with('\n').then_some(line)
}

/// Asks a running Berilo to open `urls` (a window, for none); `true` when
/// one took them all.
pub fn hand_over(runtime: &Path, urls: &[String]) -> bool {
    let requests: Vec<Request> = if urls.is_empty() {
        vec![Request::Open(String::new())]
    } else {
        urls.iter().map(|u| Request::Open(u.clone())).collect()
    };
    requests.iter().all(|request| {
        let Ok(stream) = UnixStream::connect(socket_path(runtime)) else {
            return false;
        };
        if !same_user(&stream) {
            return false;
        }
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        let mut writer = &stream;
        writer.write_all(request.line().as_bytes()).is_ok()
            && read_line(&stream).and_then(|l| Reply::parse(&l)) == Some(Reply::Ok)
    })
}

/// Listens for later launches and the pinentry. `open` takes an address to
/// the window; false when the window is gone. `Err` when the folder is not
/// private or the socket cannot be bound.
pub fn listen(
    runtime: &Path,
    nonces: Nonces,
    open: impl Fn(String) -> bool + Send + 'static,
) -> std::io::Result<()> {
    let dir = private_dir(runtime)?;
    let path = dir.join(berilo_core::instance::SOCKET);
    // A socket nobody answers on is left from a crash.
    if UnixStream::connect(&path).is_err() {
        let _ = std::fs::remove_file(&path);
    }
    let listener = UnixListener::bind(&path)?;
    std::thread::Builder::new()
        .name("berilo-instance".to_owned())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                if !same_user(&stream) {
                    continue;
                }
                let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                let reply = match read_line(&stream).and_then(|l| Request::parse(&l)) {
                    Some(Request::Open(url)) => {
                        if !open(url) {
                            return;
                        }
                        Reply::Ok
                    }
                    Some(Request::Pin(nonce)) => {
                        nonces.allowed(&nonce).map_or(Reply::No, Reply::Yes)
                    }
                    None => Reply::No,
                };
                let mut writer = &stream;
                let _ = writer.write_all(reply.line().as_bytes());
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_answers_only_while_its_call_runs() {
        let nonces = Nonces::default();
        let held = nonces.allow("n1", "a@b.c");
        assert_eq!(nonces.allowed("n1").as_deref(), Some("a@b.c"));
        assert_eq!(
            nonces.allowed("n1").as_deref(),
            Some("a@b.c"),
            "a second prompt of the same call"
        );
        assert_eq!(nonces.allowed("n2"), None, "never allowed");
        drop(held);
        assert_eq!(nonces.allowed("n1"), None, "the call ended");
    }

    #[test]
    fn second_launch_hands_over_and_pinentry_is_answered() {
        let runtime = std::env::temp_dir().join(format!("berilo-inst-{}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&runtime)
            .unwrap_or(());
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let nonces = Nonces::default();
        assert!(listen(&runtime, nonces.clone(), move |url| tx.send(url).is_ok()).is_ok());
        assert!(hand_over(&runtime, &["https://a.example/".to_owned()]));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).ok().as_deref(),
            Some("https://a.example/")
        );
        let held = nonces.allow("0123456789abcdef0123456789abcdef", "a@b.c");
        let ask = |nonce: &str| {
            let stream = UnixStream::connect(socket_path(&runtime)).ok()?;
            let mut w = &stream;
            w.write_all(Request::Pin(nonce.to_owned()).line().as_bytes())
                .ok()?;
            read_line(&stream).and_then(|l| Reply::parse(&l))
        };
        assert_eq!(
            ask("0123456789abcdef0123456789abcdef"),
            Some(Reply::Yes("a@b.c".into()))
        );
        assert_eq!(
            ask("0123456789abcdef0123456789abcdef"),
            Some(Reply::Yes("a@b.c".into())),
            "still running"
        );
        drop(held);
        assert_eq!(ask("0123456789abcdef0123456789abcdef"), Some(Reply::No));
        let _ = std::fs::remove_dir_all(&runtime);
    }
}
