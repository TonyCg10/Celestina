//! Berilo's Bitwarden vault through the suite's `rbw` (threat model 7):
//! calls, matching, fill checks, the panel's model and what locks it.

pub mod control;
pub mod panel;
pub use berilo_vault_io::{fill, lock, matching, rbw, secret};
pub mod worker;

use std::path::Path;

use panel::{Off, Status};
use rbw::{Call, Expected, Failure, Item, Rbw};
use secret::Secret;

/// Default for `lock_timeout` (7.2), seconds.
pub const LOCK_TIMEOUT: u32 = 900;
const SYNC_INTERVAL: u32 = 3600;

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

/// Writes Berilo's settings into `rbw`'s profile (7.2). The server URLs
/// are unset unless a test build passes one.
pub fn configure(rbw: &Rbw, expected: &Expected, lock_timeout: u32) -> Result<(), Failure> {
    let set =
        |key: &'static str, value: String| rbw.run(&Call::ConfigSet(key, value), "").map(|_| ());
    set("email", expected.email.clone())?;
    set("pinentry", expected.pinentry.clone())?;
    set("lock_timeout", lock_timeout.clamp(60, 3600).to_string())?;
    set("sync_interval", SYNC_INTERVAL.to_string())?;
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
    match prompt(&Call::Login) {
        Err(Failure::NotLoggedIn) => {
            prompt(&Call::Register)?;
            prompt(&Call::Login).map(|_| ())
        }
        other => other.map(|_| ()),
    }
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
    runtime_dir.is_some_and(|dir| lock::end_agent(&lock::pidfile(dir), &rbw.paths().agent))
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

#[cfg(test)]
mod tests {
    #[test]
    fn no_secret_in_logs() {
        // Nothing in the vault logs or prints; failures carry a class only.
        let sources = [
            include_str!("mod.rs"),
            include_str!("../../vault-io/src/rbw.rs"),
            include_str!("../../vault-io/src/fill.rs"),
            include_str!("panel.rs"),
            include_str!("../../vault-io/src/matching.rs"),
            include_str!("../../vault-io/src/lock.rs"),
        ];
        for source in sources {
            let code = source.split("#[cfg(test)]").next().unwrap_or(source);
            for banned in ["tracing::", "println!", "eprintln!", "dbg!", "log::"] {
                assert!(!code.contains(banned), "{banned} in vault code");
            }
        }
        assert_eq!(
            format!("{:?}", super::rbw::Failure::WrongPassword),
            "WrongPassword"
        );
    }

    #[test]
    fn nonces_are_fresh() {
        let a = super::nonce().unwrap_or_default();
        assert_eq!(a.len(), 32);
        assert_ne!(Some(a), super::nonce());
    }
}
