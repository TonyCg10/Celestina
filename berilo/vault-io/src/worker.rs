//! The vault's worker thread: runs [`Job`]s one at a time against `rbw`,
//! each prompting call under a fresh nonce the pinentry can ask about.

use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use celestina_app::Sender;

use super::{
    control::{Done, Job},
    fill::{Seen, SEEN_FILE},
    focus::{CodeRead, FocusAnswer, FocusAsk, Found, CODES_MAX},
    items::{self, Field, ItemAnswer, ItemJob},
    menu::{totp_left, unix_now, Off, Status},
    nonces::Nonces,
    rbw::{Call, Env, Expected, Failure, Paths, Rbw},
    rules::{valid_server, Terms},
    save_offer::{Never, NEVER_FILE},
};

pub const ACCOUNT_FILE: &str = "boveda/cuenta.toml";
const ACCOUNT_MAX_BYTES: u64 = 4096;

/// The agent's lock after inactivity, in minutes (7.2: 60–3600 s).
pub const LOCK_MINUTES_DEFAULT: u32 = 15;

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Account {
    email: String,
    #[serde(default = "lock_minutes_default")]
    lock_minutes: u32,
    /// The own server the account was connected to: a record, only ever
    /// compared with the settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    server: Option<String>,
}

fn lock_minutes_default() -> u32 {
    LOCK_MINUTES_DEFAULT
}

/// An address the settings field may hand to `rbw`: one `@`, no space or
/// control character, at most 254 bytes.
pub fn valid_email(email: &str) -> bool {
    let email = email.trim();
    email.len() <= 254
        && email.matches('@').count() == 1
        && !email.starts_with('@')
        && !email.ends_with('@')
        && !email.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn read(data: &Path) -> Option<Account> {
    let path = data.join(ACCOUNT_FILE);
    if std::fs::metadata(&path).ok()?.len() > ACCOUNT_MAX_BYTES {
        return None;
    }
    let account: Account = toml::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let server_ok = account.server.as_deref().is_none_or(valid_server);
    (server_ok && valid_email(&account.email)).then_some(account)
}

fn expected(account: Account) -> Expected {
    Expected {
        email: account.email.trim().to_owned(),
        pinentry: Paths::system().pinentry.to_string_lossy().into_owned(),
        base_url: account.server,
    }
}

/// The account the settings page saved, if any.
pub fn read_account(data: &Path) -> Option<Expected> {
    read(data).map(expected)
}

/// The saved lock time, in minutes (1–60).
pub fn read_lock_minutes(data: &Path) -> u32 {
    read(data).map_or(LOCK_MINUTES_DEFAULT, |a| a.lock_minutes.clamp(1, 60))
}

/// Writes the account file: 0600 in a 0700 folder, temp file then rename.
pub fn write_account(
    data: &Path,
    email: &str,
    lock_minutes: u32,
    server: Option<&str>,
) -> std::io::Result<()> {
    let text = toml::to_string(&Account {
        email: email.trim().to_owned(),
        lock_minutes: lock_minutes.clamp(1, 60),
        server: server.map(str::to_owned),
    })
    .map_err(std::io::Error::other)?;
    berilo_core::store::write_private(&data.join(ACCOUNT_FILE), text.as_bytes())
}

/// Today as `YYYY-MM-DD` (UTC), for the first-fill record.
pub fn today() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Civil from days (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

struct Worker {
    rbw: Rbw,
    data: PathBuf,
    runtime: Option<PathBuf>,
    nonces: Nonces,
    /// The saved account, on the server it was connected to.
    expected: Option<Expected>,
    terms: Terms,
}

impl Worker {
    /// The settings name another server than the account's: nothing of the
    /// vault runs until the person disconnects it.
    fn moved(&self) -> bool {
        self.expected
            .as_ref()
            .is_some_and(|e| e.base_url != self.terms.server)
    }

    /// The saved account follows the settings' times; one of another server
    /// is locked and stays as it is.
    fn follow(&mut self) -> Option<Failure> {
        let expected = self.expected.clone()?;
        if self.moved() {
            super::lock(&self.rbw, self.runtime.as_deref());
            return None;
        }
        let minutes = self.terms.lock_minutes;
        if read_lock_minutes(&self.data) != minutes {
            let server = expected.base_url.as_deref();
            if write_account(&self.data, &expected.email, minutes, server).is_err() {
                return Some(Failure::Other);
            }
        }
        match super::status(&self.rbw, Some(&expected)) {
            Status::Off(_) => None,
            _ => super::settle(&self.rbw, &expected, &self.terms).err(),
        }
    }

    fn connect(&mut self, email: &str, lock_minutes: u32) -> Result<(), Failure> {
        self.expected = read_account(&self.data);
        let server = self.terms.server.clone();
        if self.moved() || !server.as_deref().is_none_or(valid_server) {
            return Err(Failure::BadData);
        }
        // Held in memory for the pinentry's nonce, saved only once the login
        // happened: Berilo may close while it waits.
        let new_account = self.expected.is_none();
        let account = expected(Account {
            email: email.to_owned(),
            lock_minutes,
            server: server.clone(),
        });
        let sync = self.terms.sync_secs;
        super::configure_with(&self.rbw, &account, lock_minutes * 60, sync)?;
        self.expected = Some(account);
        // Each prompting call of the setup under its own nonce (login,
        // register, login).
        let result = super::log_in(&self.prompt(), server.is_none()).and_then(|()| {
            write_account(&self.data, email, lock_minutes, server.as_deref())
                .map_err(|_| Failure::Other)
        });
        if result.is_err() && new_account {
            // A login that failed half-way leaves tokens on disk, one that
            // timed out goes on in the agent: neither has a button here.
            super::disconnect(&self.rbw, self.runtime.as_deref());
        }
        result
    }

    /// `purge` deletes the copy of the server in `rbw`'s configuration: it
    /// must be the account's.
    fn disconnect(&self) -> Result<(), Failure> {
        if let Some(expected) = self.expected.as_ref().filter(|_| self.moved()) {
            let shown = self.rbw.run(&Call::ConfigShow, "")?;
            if !super::rbw::config_matches(&shown, expected) {
                let lock = self.terms.lock_minutes * 60;
                super::configure_with(&self.rbw, expected, lock, self.terms.sync_secs)?;
            }
        }
        if super::disconnect(&self.rbw, self.runtime.as_deref()) {
            Ok(())
        } else {
            Err(Failure::Other)
        }
    }

    /// Runs `f` under a nonce allowed to prompt while it runs.
    fn prompting<T>(&self, f: impl FnOnce(&Rbw, &str) -> Result<T, Failure>) -> Result<T, Failure> {
        let Some(email) = self.expected.as_ref().map(|e| e.email.clone()) else {
            return Err(Failure::NotLoggedIn);
        };
        let nonce = super::nonce().ok_or(Failure::Other)?;
        let _allowed = self.nonces.allow(&nonce, &email);
        f(&self.rbw, &nonce)
    }

    /// Runs each prompting `rbw` call under a nonce of its own, allowed only
    /// while that call runs.
    fn prompt(&self) -> impl Fn(&Call) -> Result<zeroize::Zeroizing<Vec<u8>>, Failure> + '_ {
        |call: &Call| self.prompting(|rbw, nonce| rbw.run(call, nonce))
    }

    /// One of the menu's calls; only those that need no vault run without an
    /// account.
    fn items(&self, job: &ItemJob) -> Result<items::ItemAnswer, Failure> {
        let account = match &self.expected {
            None if job.needs_account() => return Err(Failure::NotLoggedIn),
            expected => expected.as_ref(),
        };
        items::run(&self.rbw, account, &self.terms, &self.prompt(), job)
    }

    /// The focus list's reads. No nonce is allowed for them, so the pinentry
    /// refuses whatever would ask the person something.
    fn focus(&self, ask: &FocusAsk) -> Result<FocusAnswer, Failure> {
        let account = self.expected.as_ref().ok_or(Failure::NotLoggedIn)?;
        let ids = match ask {
            FocusAsk::List => {
                return super::list(&self.rbw).map(|items| FocusAnswer::List(Found::new(items)))
            }
            FocusAsk::Codes(ids) => ids,
        };
        self.rbw
            .run(&Call::Unlocked, "")
            .map_err(|_| Failure::Locked)?;
        let silent = |call: &Call| self.rbw.run(call, "");
        let read = |job| items::run(&self.rbw, Some(account), &self.terms, &silent, &job);
        let mut codes = Vec::new();
        for id in ids.iter().take(CODES_MAX) {
            let has = match read(ItemJob::Meta(id.clone())) {
                Ok(ItemAnswer::Meta(meta)) => meta.fields.iter().any(|f| *f == Field::Totp.name()),
                Err(failure @ Failure::Locked) => return Err(failure),
                _ => false,
            };
            if !has {
                continue;
            }
            // Counted from before the read: a code never outlives its 30 s.
            let until = Instant::now() + Duration::from_secs(totp_left(unix_now()));
            let code = match read(ItemJob::Get(id.clone(), Field::Totp)) {
                Ok(ItemAnswer::Value(value)) => value.secret().ok().filter(|code| {
                    !code.is_empty() && code.as_bytes().iter().all(u8::is_ascii_alphanumeric)
                }),
                Err(failure @ Failure::Locked) => return Err(failure),
                // A master password reprompt, refused: the click asks.
                _ => None,
            };
            codes.push(CodeRead {
                item: id.clone(),
                code,
                until,
            });
        }
        Ok(FocusAnswer::Codes(codes))
    }

    /// The settings page's answer: the saved account and the state now.
    fn account(&mut self, failure: Option<Failure>) -> Done {
        self.expected = read_account(&self.data);
        Done::Account {
            email: self.expected.as_ref().map(|e| e.email.clone()),
            lock_minutes: read_lock_minutes(&self.data),
            status: match super::status(&self.rbw, self.expected.as_ref()) {
                off @ Status::Off(Off::Missing | Off::Version) => off,
                _ if self.moved() => Status::Off(Off::Server),
                status => status,
            },
            failure,
        }
    }

    fn run(&mut self, job: Job) -> Option<Done> {
        if self.moved() {
            let refused = Err(Failure::Locked);
            match job {
                Job::Unlock | Job::Configure { .. } => return Some(self.account(None)),
                Job::List => return Some(Done::Listed(Err(Failure::Locked))),
                Job::Password {
                    view,
                    item,
                    target,
                    list,
                } => {
                    return Some(Done::Password {
                        view,
                        item,
                        target,
                        list,
                        result: refused,
                    })
                }
                Job::Code {
                    view,
                    item,
                    target,
                    list,
                } => {
                    return Some(Done::Code {
                        view,
                        item,
                        target,
                        list,
                        result: refused,
                    })
                }
                Job::Focus { token, .. } => {
                    return Some(Done::Focus {
                        token,
                        result: Err(Failure::Locked),
                    })
                }
                Job::Copy { .. } => return Some(Done::Copy(refused)),
                Job::Items(job) => return Some(Done::Items(job, Err(Failure::Locked))),
                _ => {}
            }
        }
        Some(match job {
            Job::Status => self.account(None),
            Job::Rules(terms) => {
                self.terms = terms;
                self.expected = read_account(&self.data);
                let failure = self.follow();
                self.account(failure)
            }
            Job::Unlock => {
                let Some(expected) = self.expected.clone() else {
                    return Some(Done::Status(Status::Off(Off::NotSetUp)));
                };
                Done::Unlocked(
                    super::settle(&self.rbw, &expected, &self.terms)
                        .and_then(|()| super::unlock(&self.rbw, &expected, &self.prompt())),
                )
            }
            Job::List => Done::Listed(super::list(&self.rbw)),
            Job::Password {
                view,
                item,
                target,
                list,
            } => {
                let result = super::password(&self.rbw, &item, &self.prompt());
                Done::Password {
                    view,
                    item,
                    target,
                    list,
                    result,
                }
            }
            Job::Code {
                view,
                item,
                target,
                list,
            } => {
                let result = super::code(&self.rbw, &item, &self.prompt());
                Done::Code {
                    view,
                    item,
                    target,
                    list,
                    result,
                }
            }
            Job::Focus { token, ask } => Done::Focus {
                token,
                result: self.focus(&ask),
            },
            Job::Copy { item } => Done::Copy(super::password(&self.rbw, &item, &self.prompt())),
            Job::Lock => Done::Locked(super::lock(&self.rbw, self.runtime.as_deref())),
            Job::Connect {
                email,
                lock_minutes,
            } => {
                let failure = self.connect(&email, lock_minutes).err();
                self.account(failure)
            }
            Job::Disconnect => {
                let failure = self.disconnect().err();
                if failure.is_none() {
                    let _ = std::fs::remove_file(self.data.join(ACCOUNT_FILE));
                }
                self.account(failure)
            }
            Job::Configure { lock_minutes } => {
                let failure = match self.expected.clone() {
                    Some(expected) => write_account(
                        &self.data,
                        &expected.email,
                        lock_minutes,
                        expected.base_url.as_deref(),
                    )
                    .map_err(|_| Failure::Other)
                    .and_then(|()| {
                        let sync = self.terms.sync_secs;
                        super::configure_with(&self.rbw, &expected, lock_minutes * 60, sync)
                    })
                    .err(),
                    None => Some(Failure::NotLoggedIn),
                };
                self.account(failure)
            }
            Job::Items(job) => {
                let result = self.items(&job);
                Done::Items(job, result)
            }
            Job::SaveSeen(seen) => {
                let _ = seen.save(&self.data.join(SEEN_FILE));
                return None;
            }
            Job::SaveNever(never) => {
                let _ = never.save(&self.data.join(NEVER_FILE));
                return None;
            }
        })
    }
}

/// Starts the worker; the jobs' sender, and what Berilo keeps beside the
/// vault, read on the way (sent back through `kept`): the first-fill record
/// and the hosts never asked about.
pub fn start<M: Send + 'static>(
    data: PathBuf,
    nonces: Nonces,
    sender: Sender<M>,
    done: impl Fn(Done) -> M + Send + 'static,
    kept: impl FnOnce(Seen, Never) -> M + Send + 'static,
) -> Option<mpsc::Sender<Job>> {
    let (jobs, rx): (mpsc::Sender<Job>, Receiver<Job>) = mpsc::channel();
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    std::thread::Builder::new()
        .name("berilo-vault".to_owned())
        .spawn(move || {
            let record = Seen::load(&data.join(SEEN_FILE)).unwrap_or_default();
            let never = Never::load(&data.join(NEVER_FILE)).unwrap_or_default();
            if sender.send(kept(record, never)).is_err() {
                return;
            }
            let mut worker = Worker {
                rbw: Rbw::new(Paths::system(), Env::from_process()),
                data,
                runtime,
                nonces,
                expected: None,
                terms: Terms::default(),
            };
            for job in rx {
                if let Some(answer) = worker.run(job) {
                    if sender.send(done(answer)).is_err() {
                        return;
                    }
                }
            }
        })
        .ok()?;
    Some(jobs)
}

/// `rbw stop-agent` as Berilo exits, not waited for.
pub fn stop_agent_detached() {
    let paths = Paths::system();
    let mut cmd = std::process::Command::new(&paths.rbw);
    cmd.arg("stop-agent").env_clear();
    for (k, v) in Env::from_process().vars {
        cmd.env(k, v);
    }
    let _ = cmd
        .env("RBW_PROFILE", super::rbw::PROFILE)
        .env("RBW_AGENT", &paths.agent)
        .env("PATH", "/usr/bin")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;

    #[test]
    fn today_is_a_date() {
        let d = today();
        assert_eq!(d.len(), 10);
        assert!(d.starts_with("20"));
    }

    #[test]
    fn account_file_read_strictly() {
        let dir = std::env::temp_dir().join(format!("berilo-acct-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("boveda"));
        let _ = std::fs::write(dir.join(ACCOUNT_FILE), "email = \"a@b.c\"\n");
        assert_eq!(
            read_account(&dir).map(|e| e.email),
            Some("a@b.c".to_owned())
        );
        let _ = std::fs::write(
            dir.join(ACCOUNT_FILE),
            "email = \"a@b.c\"\nbase_url = \"https://evil\"\n",
        );
        assert_eq!(read_account(&dir), None, "no server switch in production");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A worker on a made-up home whose `rbw` is `tests/fake-rbw`.
    struct Bench {
        home: PathBuf,
        worker: Worker,
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.home);
        }
    }

    const OWN: &str = "https://vault.example";
    const EVIL: &str = "https://evil.example";

    fn terms(server: Option<&str>) -> Terms {
        Terms {
            server: server.map(str::to_owned),
            ..Terms::default()
        }
    }

    impl Bench {
        fn new(name: &str) -> Self {
            let home =
                std::env::temp_dir().join(format!("berilo-worker-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            let _ = std::fs::create_dir_all(&home);
            let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-rbw");
            let paths = Paths {
                rbw: fake,
                agent: "/nonexistent/agent".into(),
                pinentry: "/nonexistent/pinentry".into(),
            };
            let env = Env {
                vars: vec![("HOME".into(), home.to_string_lossy().into_owned())],
            };
            let worker = Worker {
                rbw: Rbw::new(paths, env),
                data: home.join("data"),
                runtime: None,
                nonces: Nonces::default(),
                expected: None,
                terms: Terms::default(),
            };
            Self { home, worker }
        }

        /// Runs `job`; the account and status it answers with.
        fn account(&mut self, job: Job) -> (Option<String>, Option<Status>) {
            match self.worker.run(job) {
                Some(Done::Account { email, status, .. }) => (email, Some(status)),
                _ => (None, None),
            }
        }

        fn connected(name: &str, server: Option<&str>) -> Self {
            let mut bench = Self::new(name);
            bench.account(Job::Rules(terms(server)));
            let (email, status) = bench.account(Job::Connect {
                email: "a@b.es".into(),
                lock_minutes: 15,
            });
            assert_eq!(
                (email.is_some(), status),
                (true, Some(Status::Open)),
                "{name}"
            );
            let _ = bench.calls();
            bench
        }

        /// The calls since the last time.
        fn calls(&self) -> Vec<String> {
            let path = self.home.join("calls");
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let _ = std::fs::remove_file(path);
            text.lines().map(str::to_owned).collect()
        }

        fn config(&self, key: &str) -> Option<String> {
            std::fs::read_to_string(self.home.join("cfg").join(key)).ok()
        }

        fn tamper(&self, key: &str, value: &str) {
            let _ = std::fs::write(self.home.join("cfg").join(key), value);
        }
    }

    /// Calls that prompt, reach a server or change the account.
    fn moves(calls: &[String]) -> Vec<&String> {
        let banned = [
            "login", "register", "unlock", "sync", "list", "get", "code", "add", "purge", "config",
        ];
        calls
            .iter()
            .filter(|c| {
                let word = c.split(' ').next().unwrap_or_default();
                banned.contains(&word) && *c != "config show"
            })
            .collect()
    }

    #[test]
    fn the_defaults_write_what_they_did_and_then_nothing() {
        let mut b = Bench::connected("defaults", None);
        assert_eq!(b.config("lock_timeout").as_deref(), Some("900"));
        assert_eq!(b.config("sync_interval").as_deref(), Some("3600"));
        assert_eq!(b.config("base_url"), None);
        let file = std::fs::read_to_string(b.worker.data.join(ACCOUNT_FILE)).unwrap_or_default();
        assert_eq!(file, "email = \"a@b.es\"\nlock_minutes = 15\n");
        let (_, status) = b.account(Job::Rules(Terms::default()));
        assert_eq!(status, Some(Status::Open), "the same rules lock nothing");
        assert_eq!(moves(&b.calls()), Vec::<&String>::new());
    }

    #[test]
    fn a_cancelled_connect_leaves_no_account() {
        let mut b = Bench::new("cancel");
        let _ = std::fs::write(b.home.join("cancel"), "");
        let (email, status) = b.account(Job::Connect {
            email: "a@b.es".into(),
            lock_minutes: 15,
        });
        assert_eq!((email, status), (None, Some(Status::Off(Off::NotSetUp))));
        assert!(!b.worker.data.join(ACCOUNT_FILE).exists());
        // Nothing of the try stays: no copy on disk, no agent.
        let calls = b.calls();
        for cleanup in ["purge", "stop-agent"] {
            assert!(calls.iter().any(|c| c == cleanup), "{cleanup}: {calls:?}");
        }
    }

    /// Bitwarden's cloud refuses the login of a device it does not know.
    #[test]
    fn a_new_device_is_registered_and_then_logs_in() {
        let mut b = Bench::new("device");
        let _ = std::fs::write(b.home.join("newdevice"), "");
        let (email, _) = b.account(Job::Connect {
            email: "a@b.es".into(),
            lock_minutes: 15,
        });
        assert_eq!(email.as_deref(), Some("a@b.es"));
        let calls = b.calls();
        let steps: Vec<_> = calls
            .iter()
            .filter(|c| *c == "login" || *c == "register")
            .collect();
        assert_eq!(steps, ["login", "register", "login"]);
    }

    /// A 400 from a person's own server is not a device to register.
    #[test]
    fn an_own_server_is_not_asked_for_an_api_key() {
        let mut b = Bench::new("own-device");
        let _ = std::fs::write(b.home.join("newdevice"), "");
        b.account(Job::Rules(terms(Some(OWN))));
        let _ = b.calls();
        let (email, _) = b.account(Job::Connect {
            email: "a@b.es".into(),
            lock_minutes: 15,
        });
        assert_eq!(email, None);
        assert!(!b.calls().iter().any(|c| c == "register"));
    }

    /// Berilo closed with the pinentry up must not find an account later.
    #[test]
    fn the_account_is_saved_only_after_the_login() {
        let mut b = Bench::new("order");
        b.account(Job::Connect {
            email: "a@b.es".into(),
            lock_minutes: 15,
        });
        let calls = b.calls();
        assert!(!calls.iter().any(|c| c == "saved early"), "{calls:?}");
        assert!(b.worker.data.join(ACCOUNT_FILE).exists());
    }

    #[test]
    fn the_times_reach_the_configuration_and_the_account() {
        let mut b = Bench::connected("times", None);
        for (lock_minutes, sync_secs) in [(5, 900), (60, 21_600), (15, 3600)] {
            b.account(Job::Rules(Terms {
                lock_minutes,
                sync_secs,
                server: None,
            }));
            let lock = (lock_minutes * 60).to_string();
            assert_eq!(b.config("lock_timeout"), Some(lock));
            assert_eq!(b.config("sync_interval"), Some(sync_secs.to_string()));
            assert_eq!(read_lock_minutes(&b.worker.data), lock_minutes);
        }
        // Changed outside: the settings hold again before the unlock.
        b.tamper("lock_timeout", "86400");
        assert!(matches!(
            b.worker.run(Job::Unlock),
            Some(Done::Unlocked(Ok(true)))
        ));
        assert_eq!(b.config("lock_timeout").as_deref(), Some("900"));
    }

    #[test]
    fn an_own_server_is_written_as_its_origin_alone() {
        let mut b = Bench::connected("own", Some(OWN));
        assert_eq!(b.config("base_url").as_deref(), Some(OWN));
        for key in ["identity_url", "ui_url", "notifications_url"] {
            assert_eq!(b.config(key), None, "{key}");
        }
        assert_eq!(
            read_account(&b.worker.data).and_then(|e| e.base_url),
            Some(OWN.to_owned())
        );
        b.account(Job::Configure { lock_minutes: 15 });
        assert_eq!(b.config("base_url").as_deref(), Some(OWN), "after a reset");
    }

    #[test]
    fn a_server_that_is_no_https_origin_gets_no_account() {
        let mut b = Bench::new("plain");
        for bad in ["http://127.0.0.1:8000", "", "https://vault.example/x"] {
            b.account(Job::Rules(terms(Some(bad))));
            let _ = b.calls();
            let (email, _) = b.account(Job::Connect {
                email: "a@b.es".into(),
                lock_minutes: 15,
            });
            assert_eq!(email, None, "{bad}");
            assert_eq!(moves(&b.calls()), Vec::<&String>::new(), "{bad}");
        }
    }

    #[test]
    fn a_configuration_changed_outside_is_refused_and_not_written_over() {
        for (server, changed) in [(None, EVIL), (Some(OWN), EVIL)] {
            let mut b = Bench::connected("outside", server);
            b.tamper("base_url", changed);
            let _ = b.calls();
            assert!(matches!(
                b.worker.run(Job::Unlock),
                Some(Done::Unlocked(Err(Failure::BadData)))
            ));
            let (_, status) = b.account(Job::Rules(Terms {
                sync_secs: 900,
                ..terms(server)
            }));
            assert_eq!(status, Some(Status::Off(Off::Config)));
            assert_eq!(b.config("base_url").as_deref(), Some(changed));
            assert_eq!(moves(&b.calls()), Vec::<&String>::new());
        }
    }

    /// However the settings came to say it: nothing is purged, configured or
    /// sent, and every job but the disconnect is refused.
    #[test]
    fn another_server_keeps_the_vault_locked_until_it_is_disconnected() {
        for (from, to) in [
            (None, Some(OWN)),
            (Some(OWN), None),
            (Some(OWN), Some(EVIL)),
        ] {
            let mut b = Bench::connected("moved", from);
            let before = b.config("base_url");
            let (email, status) = b.account(Job::Rules(terms(to)));
            assert!(email.is_some());
            assert_eq!(status, Some(Status::Off(Off::Server)));
            assert!(!b.home.join("open").exists(), "locked");
            let item = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455".to_owned();
            for job in [
                Job::Unlock,
                Job::List,
                Job::Code {
                    view: berilo_engine::ViewId(1),
                    item: item.clone(),
                    target: crate::fill::Target {
                        frame_id: "f".into(),
                        frame_url: "https://bank.example/".into(),
                        top_url: "https://bank.example/".into(),
                        commits: 1,
                        cert_exception: false,
                        devtools: false,
                    },
                    list: None,
                },
                Job::Focus {
                    token: 1,
                    ask: FocusAsk::Codes(vec![item.clone()]),
                },
                Job::Copy { item },
                Job::Configure { lock_minutes: 15 },
                Job::Status,
                Job::Connect {
                    email: "c@d.es".into(),
                    lock_minutes: 15,
                },
            ] {
                b.worker.run(job);
            }
            assert_eq!(moves(&b.calls()), Vec::<&String>::new(), "{from:?} {to:?}");
            assert_eq!(b.config("base_url"), before);
            let kept = read_account(&b.worker.data);
            assert_eq!(
                kept.map(|e| (e.email, e.base_url)),
                Some(("a@b.es".into(), before.clone()))
            );

            // Confirmed: the old server's copy goes, then the new one is free.
            let (email, status) = b.account(Job::Disconnect);
            assert_eq!((email, status), (None, Some(Status::Off(Off::NotSetUp))));
            let purged = format!("purged {}", from.unwrap_or("bitwarden"));
            assert!(b.calls().contains(&purged));
            b.account(Job::Connect {
                email: "a@b.es".into(),
                lock_minutes: 15,
            });
            assert_eq!(b.config("base_url").as_deref(), to);
        }
    }

    #[test]
    fn the_menus_jobs_answer_with_what_was_asked() {
        let mut b = Bench::new("menu");
        let list = Job::Items(ItemJob::List);
        assert!(matches!(
            b.worker.run(list.clone()),
            Some(Done::Items(ItemJob::List, Err(Failure::NotLoggedIn)))
        ));
        assert!(matches!(
            b.worker.run(Job::Items(ItemJob::Suite)),
            Some(Done::Items(ItemJob::Suite, Ok(_)))
        ));
        let mut b = Bench::connected("menu-moved", None);
        assert!(matches!(
            b.worker.run(list.clone()),
            Some(Done::Items(ItemJob::List, Ok(_)))
        ));
        b.account(Job::Rules(terms(Some(OWN))));
        let _ = b.calls();
        assert!(matches!(
            b.worker.run(list),
            Some(Done::Items(ItemJob::List, Err(Failure::Locked)))
        ));
        assert_eq!(b.calls(), Vec::<String>::new());
    }

    const BANK: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455";

    fn focus(b: &mut Bench, ask: FocusAsk) -> Result<FocusAnswer, Failure> {
        match b.worker.run(Job::Focus { token: 7, ask }) {
            Some(Done::Focus { token: 7, result }) => result,
            _ => Err(Failure::Other),
        }
    }

    /// The pinentry refuses a call without a nonce.
    #[test]
    fn the_focus_lists_reads_never_may_prompt() {
        let mut b = Bench::connected("focus", None);
        let _ = std::fs::write(b.home.join("totp"), "481293\n");
        let _ = std::fs::remove_file(b.home.join("nonces"));
        let ids = vec![BANK.to_owned(); CODES_MAX + 2];
        let Ok(FocusAnswer::Codes(codes)) = focus(&mut b, FocusAsk::Codes(ids)) else {
            unreachable!("codes");
        };
        assert_eq!(codes.len(), CODES_MAX);
        assert_eq!(
            codes[0].code.as_ref().and_then(Secret::as_str),
            Some("481293")
        );
        assert!(focus(&mut b, FocusAsk::List).is_ok());
        let nonces = std::fs::read_to_string(b.home.join("nonces")).unwrap_or_default();
        assert!(nonces.lines().count() > CODES_MAX);
        assert!(nonces.lines().all(|line| line == "[]"), "{nonces}");
    }

    #[test]
    fn a_reprompt_or_an_odd_code_is_read_as_no_digits() {
        let mut b = Bench::connected("focus-reprompt", None);
        let ask = || FocusAsk::Codes(vec![BANK.to_owned()]);
        assert!(
            matches!(focus(&mut b, ask()), Ok(FocusAnswer::Codes(c)) if c.is_empty()),
            "no one-time code"
        );
        for (file, text) in [("totp", "48 12\n"), ("reprompt", "")] {
            let _ = std::fs::write(b.home.join(file), text);
            assert!(
                matches!(focus(&mut b, ask()), Ok(FocusAnswer::Codes(c)) if c.len() == 1 && c[0].code.is_none()),
                "{file}"
            );
        }
    }

    #[test]
    fn a_locked_vault_answers_no_focus_list() {
        let mut b = Bench::connected("focus-locked", None);
        let _ = std::fs::remove_file(b.home.join("open"));
        for ask in [FocusAsk::List, FocusAsk::Codes(vec![BANK.to_owned()])] {
            assert!(matches!(focus(&mut b, ask), Err(Failure::Locked)));
        }
        let mut b = Bench::new("focus-none");
        assert!(matches!(
            focus(&mut b, FocusAsk::List),
            Err(Failure::NotLoggedIn)
        ));
    }

    #[test]
    fn the_old_server_back_in_the_settings_needs_no_disconnect() {
        let mut b = Bench::connected("back", None);
        b.account(Job::Rules(terms(Some(OWN))));
        let (_, status) = b.account(Job::Rules(terms(None)));
        assert_eq!(status, Some(Status::Locked));
    }

    #[test]
    fn a_disconnect_purges_the_accounts_server_even_if_the_file_names_another() {
        let mut b = Bench::connected("purge", Some(OWN));
        b.tamper("base_url", EVIL);
        b.account(Job::Rules(terms(None)));
        let _ = b.calls();
        b.account(Job::Disconnect);
        assert!(b.calls().contains(&format!("purged {OWN}")));
    }
}
