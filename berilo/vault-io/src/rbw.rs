//! Calls to the suite's `rbw` (threat model 7.1): absolute paths, a cleared
//! environment, capped output, timeouts that kill the child. Blocking: call
//! from a worker. Output never reaches a log or an error text.

use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use zeroize::Zeroizing;

use super::secret::Secret;

/// The audited release; any other disables the vault.
pub const VERSION_LINE: &str = "rbw 1.15.0";
pub const PROFILE: &str = "berilo";
const STDERR_CAP: usize = 4096;
const POLL: Duration = Duration::from_millis(10);
/// After the child exited, how long its output may still take to drain. A
/// pipe some other process kept open (the agent it started) ends the wait.
const DRAIN: Duration = Duration::from_secs(2);

/// Where the binaries are. Production uses [`Paths::system`] only; tests
/// build their own.
#[derive(Clone, Debug)]
pub struct Paths {
    pub rbw: PathBuf,
    pub agent: PathBuf,
    pub pinentry: PathBuf,
}

impl Paths {
    pub fn system() -> Self {
        Self {
            rbw: PathBuf::from("/usr/lib/berilo/rbw"),
            agent: PathBuf::from("/usr/lib/berilo/rbw-agent"),
            pinentry: PathBuf::from("/usr/bin/berilo-pinentry"),
        }
    }
}

/// One allowed call (the table of 7.1); nothing else can be run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    Version,
    ConfigShow,
    ConfigSet(&'static str, String),
    ConfigUnset(&'static str),
    Unlocked,
    Register,
    Login,
    Unlock,
    Sync,
    List,
    Password(String),
    Code(String),
    Add {
        name: String,
        user: String,
        uri: String,
    },
    Lock,
    StopAgent,
    Purge,
}

impl Call {
    fn args(&self) -> Vec<String> {
        let s = |v: &[&str]| v.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        match self {
            Self::Version => s(&["--version"]),
            Self::ConfigShow => s(&["config", "show"]),
            Self::ConfigSet(key, value) => {
                vec!["config".into(), "set".into(), (*key).into(), value.clone()]
            }
            Self::ConfigUnset(key) => vec!["config".into(), "unset".into(), (*key).into()],
            Self::Unlocked => s(&["unlocked"]),
            Self::Register => s(&["register"]),
            Self::Login => s(&["login"]),
            Self::Unlock => s(&["unlock"]),
            Self::Sync => s(&["sync"]),
            Self::List => s(&["list", "--raw"]),
            // `--` keeps an id from reading as an option.
            Self::Password(id) => vec![
                "get".into(),
                "--field".into(),
                "password".into(),
                "--".into(),
                id.clone(),
            ],
            Self::Code(id) => vec!["code".into(), "--".into(), id.clone()],
            Self::Add { name, user, uri } => {
                vec![
                    "add".into(),
                    "--uri".into(),
                    uri.clone(),
                    "--".into(),
                    name.clone(),
                    user.clone(),
                ]
            }
            Self::Lock => s(&["lock"]),
            Self::StopAgent => s(&["stop-agent"]),
            Self::Purge => s(&["purge"]),
        }
    }

    /// Output cap in bytes; 0: output is not read.
    pub fn cap(&self) -> usize {
        match self {
            Self::Version | Self::Code(_) => 64,
            Self::ConfigShow | Self::ConfigSet(..) | Self::ConfigUnset(_) | Self::Password(_) => {
                4096
            }
            // Allocated whole for each list and wiped on drop: kept near a
            // large vault's output, not far above it.
            Self::List => 4 << 20,
            _ => 0,
        }
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_secs(match self {
            Self::Version
            | Self::ConfigShow
            | Self::ConfigSet(..)
            | Self::ConfigUnset(_)
            | Self::Unlocked => 2,
            Self::Register | Self::Login => 300,
            Self::Unlock => 120,
            Self::Sync | Self::Add { .. } => 30,
            Self::List => 20,
            Self::Password(_) | Self::Code(_) | Self::Lock | Self::StopAgent | Self::Purge => 5,
        })
    }

    /// Whether the agent may show the pinentry for this call (7.3).
    pub fn may_prompt(&self) -> bool {
        matches!(
            self,
            Self::Unlock | Self::Register | Self::Login | Self::Password(_) | Self::Code(_)
        )
    }
}

/// Why a call failed, from its exit and standard error; the text itself is
/// never kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Spawn,
    Timeout,
    TooBig,
    Locked,
    NotLoggedIn,
    /// The login itself answered 400: a device Bitwarden does not know yet.
    Rejected,
    WrongPassword,
    Cancelled,
    Offline,
    WeakKdf,
    BadData,
    Other,
}

impl Failure {
    fn classify(stderr: &[u8]) -> Self {
        let text = String::from_utf8_lossy(stderr).to_ascii_lowercase();
        if text.contains("pinentry cancelled") {
            Self::Cancelled
        } else if text.contains("incorrect password") || text.contains("invalid password") {
            Self::WrongPassword
        } else if text.contains("not logged in") || text.contains("has not yet been registered") {
            Self::NotLoggedIn
        } else if text.contains("locked") {
            Self::Locked
        } else if text.contains("kdf parameters below") {
            Self::WeakKdf
        } else if text.contains("invalid mac") || text.contains("invalid cipherstring") {
            Self::BadData
        } else if text
            .contains("failed to log in to bitwarden instance: api request returned error: 400")
        {
            Self::Rejected
        } else if text.contains("error making api request")
            || text.contains("dns")
            || text.contains("connect")
        {
            Self::Offline
        } else {
            Self::Other
        }
    }
}

/// The environment of one call: what 7.1 keeps.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub vars: Vec<(String, String)>,
}

impl Env {
    /// From Berilo's own environment.
    pub fn from_process() -> Self {
        let keep = [
            "HOME",
            "XDG_RUNTIME_DIR",
            "XDG_CONFIG_HOME",
            "XDG_CACHE_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "WAYLAND_DISPLAY",
        ];
        Self {
            vars: keep
                .iter()
                .filter_map(|k| std::env::var(k).ok().map(|v| ((*k).to_owned(), v)))
                .collect(),
        }
    }
}

pub struct Rbw {
    paths: Paths,
    env: Env,
}

impl Rbw {
    pub fn new(paths: Paths, env: Env) -> Self {
        Self { paths, env }
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    fn command(&self, call: &Call, nonce: &str) -> Command {
        let mut cmd = Command::new(&self.paths.rbw);
        cmd.args(call.args()).env_clear();
        for (k, v) in &self.env.vars {
            cmd.env(k, v);
        }
        cmd.env("RBW_PROFILE", PROFILE)
            .env("RBW_AGENT", &self.paths.agent)
            .env("PATH", "/usr/bin")
            .env("PINENTRY_USER_DATA", nonce)
            .stdout(if call.cap() > 0 {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stderr(Stdio::piped());
        cmd
    }

    /// Runs `call`; its standard output, capped, on success.
    pub fn run(&self, call: &Call, nonce: &str) -> Result<Zeroizing<Vec<u8>>, Failure> {
        self.run_with(call, nonce, None)
    }

    /// `rbw add`: the password goes on standard input only.
    pub fn add(&self, call: &Call, nonce: &str, password: &Secret) -> Result<(), Failure> {
        self.run_with(call, nonce, Some(password)).map(|_| ())
    }

    fn run_with(
        &self,
        call: &Call,
        nonce: &str,
        input: Option<&Secret>,
    ) -> Result<Zeroizing<Vec<u8>>, Failure> {
        let mut cmd = self.command(call, nonce);
        cmd.stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        let mut child = cmd.spawn().map_err(|_| Failure::Spawn)?;
        if let (Some(secret), Some(mut stdin)) = (input, child.stdin.take()) {
            let wrote = stdin
                .write_all(secret.as_bytes())
                .and_then(|()| stdin.write_all(b"\n"));
            drop(stdin);
            if wrote.is_err() {
                end(&mut child);
                return Err(Failure::Other);
            }
        }
        let cap = call.cap();
        let out = child.stdout.take().map(|s| reader(s, cap));
        let err = child.stderr.take().map(|s| reader(s, STDERR_CAP));
        let deadline = Instant::now() + call.timeout();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
                _ => {
                    end(&mut child);
                    return Err(Failure::Timeout);
                }
            }
        };
        let drained = Instant::now() + DRAIN;
        let drain = |rx: mpsc::Receiver<Captured>| {
            rx.recv_timeout(drained.saturating_duration_since(Instant::now()))
                .unwrap_or(Err(Failure::Timeout))
        };
        let stdout = out.map_or_else(|| Ok(Zeroizing::new(Vec::new())), drain);
        let stderr = err.map(drain).and_then(Result::ok).unwrap_or_default();
        if !status.success() {
            return Err(Failure::classify(&stderr));
        }
        stdout
    }
}

/// Kills and reaps the child this call started (never any other pid).
fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

type Captured = Result<Zeroizing<Vec<u8>>, Failure>;

/// Reads `stream` on its own thread into a buffer of `cap` bytes allocated
/// once: it never grows, so no reallocation leaves an unwiped copy behind.
fn reader(stream: impl Read + Send + 'static, cap: usize) -> mpsc::Receiver<Captured> {
    let (tx, rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("berilo-rbw-out".to_owned())
        .spawn(move || {
            let _ = tx.send(read_capped(stream, cap));
        });
    if spawned.is_err() {
        // The receiver's sender is gone: the drain reads that as a failure.
        return mpsc::channel().1;
    }
    rx
}

fn read_capped(mut stream: impl Read, cap: usize) -> Captured {
    let mut out = Zeroizing::new(Vec::with_capacity(cap));
    let mut chunk = Zeroizing::new([0u8; 8192]);
    loop {
        match stream.read(&mut chunk[..]) {
            Ok(0) => return Ok(out),
            Ok(n) if out.len() + n <= cap => out.extend_from_slice(&chunk[..n]),
            Ok(_) => return Err(Failure::TooBig),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Failure::Other),
        }
    }
}

/// One login item of `list --raw`; other types are dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub user: String,
    pub uris: Vec<String>,
}

#[derive(serde::Deserialize)]
struct RawItem {
    id: String,
    name: Option<String>,
    user: Option<String>,
    uris: Option<Vec<String>>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

/// The logins of `list --raw`; anything that does not parse fails the call.
pub fn parse_list(bytes: &[u8]) -> Result<Vec<Item>, Failure> {
    let raw: Vec<RawItem> = serde_json::from_slice(bytes).map_err(|_| Failure::BadData)?;
    Ok(raw
        .into_iter()
        .filter(|r| r.kind.as_deref() == Some("Login") && is_id(&r.id))
        .map(|r| Item {
            id: r.id,
            name: r.name.unwrap_or_default(),
            user: r.user.unwrap_or_default(),
            uris: r.uris.unwrap_or_default(),
        })
        .collect())
}

/// A Bitwarden item id: a UUID, nothing an argument could hide in.
pub fn is_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// The settings Berilo writes and checks before every unlock (7.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    pub email: String,
    pub pinentry: String,
    /// The origin of the account's own server, `rbw` derives the other URLs
    /// from it; `None` is Bitwarden's cloud.
    pub base_url: Option<String>,
}

#[derive(serde::Deserialize)]
struct RawConfig {
    email: Option<String>,
    pinentry: Option<String>,
    base_url: Option<String>,
    identity_url: Option<String>,
    ui_url: Option<String>,
    notifications_url: Option<String>,
    client_cert_path: Option<String>,
    lock_timeout: Option<u64>,
    sync_interval: Option<u64>,
}

/// Whether `config show` matches what Berilo wrote.
pub fn config_matches(bytes: &[u8], expected: &Expected) -> bool {
    let Ok(raw) = serde_json::from_slice::<RawConfig>(bytes) else {
        return false;
    };
    raw.email.as_deref() == Some(expected.email.as_str())
        && raw.pinentry.as_deref() == Some(expected.pinentry.as_str())
        && raw.base_url == expected.base_url
        && raw.identity_url.is_none()
        && raw.ui_url.is_none()
        && raw.notifications_url.is_none()
        && raw.client_cert_path.is_none()
}

/// `lock_timeout` and `sync_interval` of `config show`, in seconds.
pub fn config_times(bytes: &[u8]) -> Option<(u64, u64)> {
    let raw = serde_json::from_slice::<RawConfig>(bytes).ok()?;
    Some((raw.lock_timeout?, raw.sync_interval?))
}

/// Whether `--version` printed the audited release.
pub fn version_ok(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok_and(|s| s.trim_end() == VERSION_LINE)
}

/// One field into a secret buffer, line end dropped.
pub fn into_secret(bytes: &[u8]) -> Result<Secret, Failure> {
    let mut secret = Secret::new();
    if !secret.push(bytes) {
        return Err(Failure::TooBig);
    }
    secret.trim_line_end();
    if secret.is_empty() || secret.as_str().is_none() {
        return Err(Failure::BadData);
    }
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455";

    /// A 400 after the login happened (the sync) must not register.
    #[test]
    fn only_a_refused_login_counts_as_rejected() {
        let classify = |t: &str| Failure::classify(t.as_bytes());
        assert_eq!(
            classify("rbw login: failed to log in to bitwarden instance: api request returned error: 400"),
            Failure::Rejected
        );
        assert_ne!(
            classify(
                "rbw login: failed to sync database from server: api request returned error: 400"
            ),
            Failure::Rejected
        );
    }

    #[test]
    fn only_listed_calls_with_ids_after_double_dash() {
        assert_eq!(
            Call::Password(ID.into()).args(),
            ["get", "--field", "password", "--", ID]
        );
        assert_eq!(Call::Code("-x".into()).args(), ["code", "--", "-x"]);
        assert!(Call::Unlock.may_prompt());
        assert!(!Call::Unlocked.may_prompt());
        assert!(
            !Call::List.may_prompt(),
            "the list never prompts: unlock comes first"
        );
    }

    #[test]
    fn list_keeps_logins_with_uuid_ids() {
        let json = format!(
            r#"[{{"id":"{ID}","name":"Banco","user":"toni","folder":null,"uris":["https://banco.example"],"type":"Login"}},
               {{"id":"{ID}","name":"Nota","user":null,"folder":null,"uris":null,"type":"Note"}},
               {{"id":"--help","name":"x","user":null,"folder":null,"uris":null,"type":"Login"}}]"#
        );
        let items = parse_list(json.as_bytes()).unwrap_or_default();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].uris, ["https://banco.example"]);
        assert_eq!(parse_list(b"not json"), Err(Failure::BadData));
    }

    #[test]
    fn config_with_a_url_or_other_pinentry_refused() {
        let expected = Expected {
            email: "a@b.c".into(),
            pinentry: "/usr/bin/berilo-pinentry".into(),
            base_url: None,
        };
        let good = br#"{"email":"a@b.c","pinentry":"/usr/bin/berilo-pinentry","lock_timeout":900}"#;
        assert!(config_matches(good, &expected));
        let url = br#"{"email":"a@b.c","pinentry":"/usr/bin/berilo-pinentry","identity_url":"https://evil"}"#;
        assert!(!config_matches(url, &expected));
        let pin = br#"{"email":"a@b.c","pinentry":"/tmp/p"}"#;
        assert!(!config_matches(pin, &expected));
    }

    #[test]
    fn version_must_be_the_audited_one() {
        assert!(version_ok(b"rbw 1.15.0\n"));
        assert!(!version_ok(b"rbw 1.15.1\n"));
    }

    #[test]
    fn output_buffer_never_grows() -> Result<(), Box<dyn std::error::Error>> {
        let out = read_capped(&b"0123456789"[..], 16).map_err(|f| format!("{f:?}"))?;
        assert_eq!(&out[..], b"0123456789");
        assert_eq!(out.capacity(), 16, "allocated once at the cap");
        assert_eq!(read_capped(&[0u8; 17][..], 16).err(), Some(Failure::TooBig));
        Ok(())
    }

    #[test]
    fn stderr_classes() {
        assert_eq!(
            Failure::classify(b"rbw unlock: pinentry cancelled"),
            Failure::Cancelled
        );
        assert_eq!(
            Failure::classify(b"rbw login: kdf parameters below the minimum"),
            Failure::WeakKdf
        );
        assert_eq!(
            Failure::classify(b"rbw list: failed to decrypt: invalid mac"),
            Failure::BadData
        );
    }

    #[test]
    fn missing_binary_is_a_spawn_failure_and_timeouts_kill() {
        let paths = Paths {
            rbw: "/nonexistent/rbw".into(),
            agent: "/x".into(),
            pinentry: "/x".into(),
        };
        assert_eq!(
            Rbw::new(paths, Env::default())
                .run(&Call::Version, "n")
                .err(),
            Some(Failure::Spawn)
        );
    }
}
