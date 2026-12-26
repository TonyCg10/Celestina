//! What locks the vault (threat model 7.4): logind's `LockedHint`, the
//! session's `Lock` signal and `PrepareForSleep(true)`; and the last resort
//! when `rbw lock` and `stop-agent` both fail.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use zbus::{
    blocking::{Connection, MessageIterator, Proxy},
    zvariant::{OwnedObjectPath, OwnedValue},
    MatchRule,
};

const LOGIN1: &str = "org.freedesktop.login1";
const SESSION_IFACE: &str = "org.freedesktop.login1.Session";
const MANAGER_IFACE: &str = "org.freedesktop.login1.Manager";
const PROPERTIES_IFACE: &str = "org.freedesktop.DBus.Properties";

/// A logind signal, reduced to what the vault needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    Lock,
    LockedHint(bool),
    PrepareForSleep(bool),
    Other,
}

/// Whether the signal locks the vault. A forged one can only lock.
pub fn locks(signal: &Signal) -> bool {
    matches!(
        signal,
        Signal::Lock | Signal::LockedHint(true) | Signal::PrepareForSleep(true)
    )
}

/// The same under the person's settings (11, V1 and V2): each skips its own
/// event only.
pub fn locks_by(signal: &Signal, on_sleep: bool, on_session: bool) -> bool {
    locks(signal)
        && match signal {
            Signal::PrepareForSleep(_) => on_sleep,
            _ => on_session,
        }
}

fn our_session(conn: &Connection) -> Option<OwnedObjectPath> {
    let manager = Proxy::new(conn, LOGIN1, "/org/freedesktop/login1", MANAGER_IFACE).ok()?;
    manager
        .call::<_, _, OwnedObjectPath>("GetSessionByPID", &(std::process::id()))
        .or_else(|_| manager.call::<_, _, OwnedObjectPath>("GetSession", &("auto",)))
        .ok()
}

/// Watches logind on its own thread and calls `post` with every signal that
/// can lock; `post` returning false ends the watch. No system bus or no
/// session: nothing is watched (the agent's own timeout still runs).
pub fn watch(post: impl Fn(Signal) -> bool + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("berilo-logind".to_owned())
        .spawn(move || {
            let Ok(conn) = Connection::system() else {
                return;
            };
            let Some(session) = our_session(&conn) else {
                return;
            };
            let Ok(rule) = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender(LOGIN1)
                .map(|b| b.build())
            else {
                return;
            };
            let Ok(messages) = MessageIterator::for_match_rule(rule, &conn, Some(64)) else {
                return;
            };
            for message in messages {
                let Ok(message) = message else { continue };
                let header = message.header();
                let iface = header
                    .interface()
                    .map(|i| i.as_str().to_owned())
                    .unwrap_or_default();
                let member = header
                    .member()
                    .map(|m| m.as_str().to_owned())
                    .unwrap_or_default();
                let ours = header
                    .path()
                    .is_some_and(|p| p.as_str() == session.as_str());
                let signal = match (iface.as_str(), member.as_str()) {
                    (SESSION_IFACE, "Lock") if ours => Signal::Lock,
                    (MANAGER_IFACE, "PrepareForSleep") => message
                        .body()
                        .deserialize::<bool>()
                        .map_or(Signal::Other, Signal::PrepareForSleep),
                    (PROPERTIES_IFACE, "PropertiesChanged") if ours => {
                        type Changed = (String, HashMap<String, OwnedValue>, Vec<String>);
                        match message.body().deserialize::<Changed>() {
                            Ok((name, changed, _)) if name == SESSION_IFACE => changed
                                .get("LockedHint")
                                .and_then(|v| bool::try_from(v).ok())
                                .map_or(Signal::Other, Signal::LockedHint),
                            _ => Signal::Other,
                        }
                    }
                    _ => Signal::Other,
                };
                if locks(&signal) && !post(signal) {
                    return;
                }
            }
        });
}

/// `rbw`'s pid file for Berilo's profile.
pub fn pidfile(runtime_dir: &Path) -> PathBuf {
    runtime_dir
        .join(format!("rbw-{}", super::rbw::PROFILE))
        .join("pidfile")
}

/// The last resort of 7.4: ends the agent named in the pid file, only if
/// that pid is our user's `agent` binary, through a pidfd opened before
/// the check. Blocks briefly.
pub fn end_agent(pidfile: &Path, agent: &Path) -> bool {
    use rustix::process::{pidfd_open, pidfd_send_signal, Pid, PidfdFlags, Signal};
    let Ok(text) = std::fs::read_to_string(pidfile) else {
        return false;
    };
    let Some(pid) = text.trim().parse::<i32>().ok().and_then(Pid::from_raw) else {
        return false;
    };
    let Ok(fd) = pidfd_open(pid, PidfdFlags::empty()) else {
        return false;
    };
    let proc = PathBuf::from(format!("/proc/{}", pid.as_raw_nonzero()));
    let exe_ok = std::fs::read_link(proc.join("exe")).is_ok_and(|exe| exe == agent);
    let uid = rustix::process::getuid().as_raw();
    let owner_ok =
        std::fs::metadata(&proc).is_ok_and(|m| std::os::unix::fs::MetadataExt::uid(&m) == uid);
    exe_ok && owner_ok && pidfd_send_signal(&fd, Signal::TERM).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_lock_locks_vault() {
        assert!(locks(&Signal::Lock));
        assert!(locks(&Signal::LockedHint(true)));
        assert!(locks(&Signal::PrepareForSleep(true)));
        assert!(
            !locks(&Signal::LockedHint(false)),
            "an unlock never unlocks the vault"
        );
        assert!(!locks(&Signal::PrepareForSleep(false)));
        assert!(!locks(&Signal::Other));
    }

    #[test]
    fn each_setting_skips_its_own_event_only() {
        let sleep = Signal::PrepareForSleep(true);
        for signal in [Signal::Lock, Signal::LockedHint(true)] {
            assert!(locks_by(&signal, true, true));
            assert!(locks_by(&signal, false, true));
            assert!(!locks_by(&signal, true, false));
        }
        assert!(locks_by(&sleep, true, false));
        assert!(!locks_by(&sleep, false, true));
        assert!(!locks_by(&Signal::LockedHint(false), true, true));
    }

    #[test]
    fn end_agent_never_signals_another_binary() {
        let dir = std::env::temp_dir().join(format!("berilo-pid-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("pidfile");
        // Our own pid: a live process of our user that is not the agent.
        let _ = std::fs::write(&file, std::process::id().to_string());
        assert!(!end_agent(&file, Path::new("/usr/lib/berilo/rbw-agent")));
        let _ = std::fs::write(&file, "1");
        assert!(
            !end_agent(&file, Path::new("/usr/lib/systemd/systemd")),
            "not our user's"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
