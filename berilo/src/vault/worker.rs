//! The vault's worker thread: runs [`Job`]s one at a time against `rbw`,
//! each prompting call under a fresh nonce the pinentry can ask about.

use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{SystemTime, UNIX_EPOCH},
};

use celestina_app::Sender;

use super::{
    control::{Done, Job},
    fill::{Seen, SEEN_FILE},
    panel::{Off, Status},
    rbw::{Call, Env, Expected, Failure, Paths, Rbw},
};
use crate::instance::Nonces;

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
    valid_email(&account.email).then_some(account)
}

fn expected(email: &str) -> Expected {
    Expected {
        email: email.trim().to_owned(),
        pinentry: Paths::system().pinentry.to_string_lossy().into_owned(),
        base_url: None,
    }
}

/// The account the settings page saved, if any.
pub fn read_account(data: &Path) -> Option<Expected> {
    read(data).map(|a| expected(&a.email))
}

/// The saved lock time, in minutes (1–60).
pub fn read_lock_minutes(data: &Path) -> u32 {
    read(data).map_or(LOCK_MINUTES_DEFAULT, |a| a.lock_minutes.clamp(1, 60))
}

/// Writes the account file: 0600 in a 0700 folder, temp file then rename.
pub fn write_account(data: &Path, email: &str, lock_minutes: u32) -> std::io::Result<()> {
    let text = toml::to_string(&Account {
        email: email.trim().to_owned(),
        lock_minutes: lock_minutes.clamp(1, 60),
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
    expected: Option<Expected>,
}

impl Worker {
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

    /// The settings page's answer: the saved account and the state now.
    fn account(&mut self, failure: Option<Failure>) -> Done {
        self.expected = read_account(&self.data);
        Done::Account {
            email: self.expected.as_ref().map(|e| e.email.clone()),
            lock_minutes: read_lock_minutes(&self.data),
            status: super::status(&self.rbw, self.expected.as_ref()),
            failure,
        }
    }

    fn run(&mut self, job: Job) -> Option<Done> {
        Some(match job {
            Job::Status => self.account(None),
            Job::Unlock => {
                let Some(expected) = self.expected.clone() else {
                    return Some(Done::Status(Status::Off(Off::NotSetUp)));
                };
                Done::Unlocked(super::unlock(&self.rbw, &expected, &self.prompt()))
            }
            Job::List => Done::Listed(super::list(&self.rbw)),
            Job::Password { view, item, target } => {
                let result = super::password(&self.rbw, &item, &self.prompt());
                Done::Password {
                    view,
                    item,
                    target,
                    result,
                }
            }
            Job::Code { item } => Done::Code(super::code(&self.rbw, &item, &self.prompt())),
            Job::Copy { item } => Done::Copy(super::password(&self.rbw, &item, &self.prompt())),
            Job::Lock => Done::Locked(super::lock(&self.rbw, self.runtime.as_deref())),
            Job::Connect {
                email,
                lock_minutes,
            } => {
                let failure = match write_account(&self.data, &email, lock_minutes) {
                    Err(_) => Some(Failure::Other),
                    Ok(()) => {
                        self.expected = read_account(&self.data);
                        let expected = self.expected.clone();
                        expected.and_then(|expected| {
                            // Each prompting call of the setup under its own
                            // nonce (login, register, login).
                            super::connect(&self.rbw, &expected, lock_minutes * 60, &self.prompt())
                                .err()
                        })
                    }
                };
                self.account(failure)
            }
            Job::Disconnect => {
                let failure = (!super::disconnect(&self.rbw, self.runtime.as_deref()))
                    .then_some(Failure::Other);
                if failure.is_none() {
                    let _ = std::fs::remove_file(self.data.join(ACCOUNT_FILE));
                }
                self.account(failure)
            }
            Job::Configure { lock_minutes } => {
                let failure = match self.expected.clone() {
                    Some(expected) => write_account(&self.data, &expected.email, lock_minutes)
                        .map_err(|_| Failure::Other)
                        .and_then(|()| super::configure(&self.rbw, &expected, lock_minutes * 60))
                        .err(),
                    None => Some(Failure::NotLoggedIn),
                };
                self.account(failure)
            }
            Job::SaveSeen(seen) => {
                let _ = seen.save(&self.data.join(SEEN_FILE));
                return None;
            }
        })
    }
}

/// Starts the worker; the jobs' sender, and the first-fill record read on
/// the way (sent back through `seen`).
pub fn start<M: Send + 'static>(
    data: PathBuf,
    nonces: Nonces,
    sender: Sender<M>,
    done: impl Fn(Done) -> M + Send + 'static,
    seen: impl FnOnce(Seen) -> M + Send + 'static,
) -> Option<mpsc::Sender<Job>> {
    let (jobs, rx): (mpsc::Sender<Job>, Receiver<Job>) = mpsc::channel();
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    std::thread::Builder::new()
        .name("berilo-vault".to_owned())
        .spawn(move || {
            let record = Seen::load(&data.join(SEEN_FILE)).unwrap_or_default();
            if sender.send(seen(record)).is_err() {
                return;
            }
            let mut worker = Worker {
                rbw: Rbw::new(Paths::system(), Env::from_process()),
                data,
                runtime,
                nonces,
                expected: None,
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
}
