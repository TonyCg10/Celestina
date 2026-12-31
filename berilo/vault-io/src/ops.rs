//! Berilo's Bitwarden vault through the suite's `rbw` (threat model 7):
//! calls, matching, fill checks, the menu's model and what locks it.

use std::path::Path;

use crate::{
    menu::{Off, Status, Text},
    rbw::{self, Call, Expected, Failure, Item, Rbw},
    rules::Terms,
    secret::Secret,
};

/// Default for `lock_timeout` (7.2), seconds.
pub const LOCK_TIMEOUT: u32 = 900;

/// The vault's state at start, without starting a prompt or the agent's
/// unlock: version, configuration, locked or open.
pub fn status(rbw: &Rbw, expected: Option<&Expected>) -> Status {
    match rbw.run(&Call::Version, "") {
        Err(Failure::Spawn) => return Status::Off(Off::Missing),
        Ok(out) if rbw::version_ok(&out) => {}
        _ => return Status::Off(Off::Version),
    }
    let Some(expected) = expected else {
        return Status::Off(Off::NotSetUp);
    };
    match rbw.run(&Call::ConfigShow, "") {
        Ok(out) if rbw::config_matches(&out, expected) => {}
        _ => return Status::Off(Off::Config),
    }
    if rbw.run(&Call::Unlocked, "").is_ok() {
        Status::Open
    } else {
        Status::Locked
    }
}

fn set(rbw: &Rbw, key: &'static str, value: String) -> Result<(), Failure> {
    rbw.run(&Call::ConfigSet(key, value), "").map(|_| ())
}

fn set_times(rbw: &Rbw, lock_timeout: u32, sync_interval: u32) -> Result<(), Failure> {
    let lock_timeout = lock_timeout.clamp(60, 3600);
    set(rbw, "lock_timeout", lock_timeout.to_string())?;
    set(rbw, "sync_interval", sync_interval.to_string())
}

/// Writes Berilo's configuration into `rbw`'s profile (7.2) with the default
/// sync interval.
pub fn configure(rbw: &Rbw, expected: &Expected, lock_timeout: u32) -> Result<(), Failure> {
    configure_with(rbw, expected, lock_timeout, Terms::default().sync_secs)
}

/// The same with the person's sync interval. The URLs but the server's own
/// are unset: `rbw` derives them from it.
pub fn configure_with(
    rbw: &Rbw,
    expected: &Expected,
    lock_timeout: u32,
    sync_interval: u32,
) -> Result<(), Failure> {
    let set = |key: &'static str, value: String| set(rbw, key, value);
    set("email", expected.email.clone())?;
    set("pinentry", expected.pinentry.clone())?;
    set_times(rbw, lock_timeout, sync_interval)?;
    match &expected.base_url {
        Some(url) => set("base_url", url.clone())?,
        None => rbw.run(&Call::ConfigUnset("base_url"), "").map(|_| ())?,
    }
    for key in [
        "identity_url",
        "ui_url",
        "notifications_url",
        "client_cert_path",
    ] {
        rbw.run(&Call::ConfigUnset(key), "")?;
    }
    Ok(())
}

/// Puts `rbw`'s two times back to the person's. A configuration that differs
/// in anything else changed outside: it is refused, never written over.
pub fn settle(rbw: &Rbw, expected: &Expected, terms: &Terms) -> Result<(), Failure> {
    let out = rbw.run(&Call::ConfigShow, "")?;
    if !rbw::config_matches(&out, expected) {
        return Err(Failure::BadData);
    }
    let (lock, sync) = (terms.lock_minutes * 60, terms.sync_secs);
    if rbw::config_times(&out) == Some((lock.into(), sync.into())) {
        return Ok(());
    }
    set_times(rbw, lock, sync)
}

/// Unlock from the native gesture: the configuration is checked first; a
/// failed sync after it only marks the panel offline (`Ok(false)`).
pub fn unlock(rbw: &Rbw, expected: &Expected, prompt: &Prompting) -> Result<bool, Failure> {
    match rbw.run(&Call::ConfigShow, "") {
        Ok(out) if rbw::config_matches(&out, expected) => {}
        Ok(_) => return Err(Failure::BadData),
        Err(e) => return Err(e),
    }
    prompt(&Call::Unlock)?;
    Ok(rbw.run(&Call::Sync, "").is_ok())
}

/// The logins, after checking the vault is open (never starts a prompt).
pub fn list(rbw: &Rbw) -> Result<Vec<Item>, Failure> {
    rbw.run(&Call::Unlocked, "").map_err(|_| Failure::Locked)?;
    rbw::parse_list(&rbw.run(&Call::List, "")?)
}

/// One password for one fill: the item must still be listed (audit F11).
pub fn password(rbw: &Rbw, id: &str, prompt: &Prompting) -> Result<Secret, Failure> {
    if !rbw::is_id(id) || !list(rbw)?.iter().any(|i| i.id == id) {
        return Err(Failure::BadData);
    }
    rbw::into_secret(&prompt(&Call::Password(id.to_owned()))?)
}

/// One code, under the same rule.
pub fn code(rbw: &Rbw, id: &str, prompt: &Prompting) -> Result<Secret, Failure> {
    if !rbw::is_id(id) || !list(rbw)?.iter().any(|i| i.id == id) {
        return Err(Failure::BadData);
    }
    let secret = rbw::into_secret(&prompt(&Call::Code(id.to_owned()))?)?;
    if secret.as_bytes().iter().all(u8::is_ascii_alphanumeric) {
        Ok(secret)
    } else {
        Err(Failure::BadData)
    }
}

/// One `rbw` call that may show the pinentry, run under a nonce of its own.
pub type Prompting<'a> = dyn Fn(&Call) -> Result<zeroize::Zeroizing<Vec<u8>>, Failure> + 'a;

/// Setup from settings (7.2): the configuration, then `login`; an account
/// this device never registered gets `register` first (Bitwarden's cloud
/// asks for the personal API key through the pinentry). Each prompting call
/// goes through `prompt`, so no nonce outlives its call.
pub fn connect(
    rbw: &Rbw,
    expected: &Expected,
    lock_timeout: u32,
    prompt: &Prompting<'_>,
) -> Result<(), Failure> {
    configure(rbw, expected, lock_timeout)?;
    log_in(prompt, expected.base_url.is_none())
}

/// The prompting half of [`connect`].
pub fn log_in(prompt: &Prompting<'_>, cloud: bool) -> Result<(), Failure> {
    match prompt(&Call::Login) {
        // Registering takes the person's API key, so only once a login failed.
        Err(Failure::NotLoggedIn) => register(prompt),
        // Only Bitwarden's cloud refuses a device it does not know.
        Err(Failure::Rejected) if cloud => register(prompt),
        other => other.map(|_| ()),
    }
}

fn register(prompt: &Prompting<'_>) -> Result<(), Failure> {
    prompt(&Call::Register)?;
    prompt(&Call::Login).map(|_| ())
}

/// "Disconnect the vault": locked, the local encrypted copy purged, the
/// agent stopped. The account stays in Bitwarden.
pub fn disconnect(rbw: &Rbw, runtime_dir: Option<&Path>) -> bool {
    let locked = lock(rbw, runtime_dir);
    let purged = rbw.run(&Call::Purge, "").is_ok();
    let _ = rbw.run(&Call::StopAgent, "");
    locked && purged
}

/// Locks by every means 7.4 allows, in order; `true` once one worked.
pub fn lock(rbw: &Rbw, runtime_dir: Option<&Path>) -> bool {
    if rbw.run(&Call::Lock, "").is_ok() || rbw.run(&Call::StopAgent, "").is_ok() {
        return true;
    }
    runtime_dir
        .is_some_and(|dir| crate::lock::end_agent(&crate::lock::pidfile(dir), &rbw.paths().agent))
}

/// The nonce of one call for `PINENTRY_USER_DATA`: 16 random bytes in hex
/// from the kernel. `None` if the kernel source cannot be read.
pub fn nonce() -> Option<String> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// `n` digits from the system's random source.
pub fn random_digits(n: usize) -> Option<Text> {
    use std::io::Read;
    let mut source = std::fs::File::open("/dev/urandom").ok()?;
    let mut out = zeroize::Zeroizing::new(String::with_capacity(n));
    let mut byte = [0u8];
    while out.len() < n {
        source.read_exact(&mut byte).ok()?;
        // Past 250 the last digits would come up more often.
        if byte[0] < 250 {
            out.push(char::from(b'0' + byte[0] % 10));
        }
    }
    Some(Text::from(std::mem::take(&mut *out)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_secret_in_logs() {
        // Nothing in the vault logs or prints; failures carry a class only.
        let sources = [
            include_str!("ops.rs"),
            include_str!("rbw.rs"),
            include_str!("fill.rs"),
            include_str!("focus.rs"),
            include_str!("save_offer.rs"),
            include_str!("menu/mod.rs"),
            include_str!("menu/list.rs"),
            include_str!("menu/detail.rs"),
            include_str!("menu/form.rs"),
            include_str!("menu/trash.rs"),
            include_str!("menu/generator.rs"),
            include_str!("control.rs"),
            include_str!("items.rs"),
            include_str!("worker.rs"),
            include_str!("matching.rs"),
            include_str!("lock.rs"),
            include_str!("rules.rs"),
        ];
        for source in sources {
            let code = source.split("#[cfg(test)]").next().unwrap_or(source);
            for banned in ["tracing::", "println!", "eprintln!", "dbg!", "log::"] {
                assert!(!code.contains(banned), "{banned} in vault code");
            }
        }
        assert_eq!(
            format!("{:?}", crate::rbw::Failure::WrongPassword),
            "WrongPassword"
        );
    }

    #[test]
    fn random_digits_are_digits() {
        let digits = super::random_digits(64).unwrap_or_default();
        assert_eq!(digits.as_str().len(), 64);
        assert!(digits.as_str().bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn nonces_are_fresh() {
        let a = super::nonce().unwrap_or_default();
        assert_eq!(a.len(), 32);
        assert_ne!(Some(a), super::nonce());
    }
}
