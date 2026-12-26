//! History: `/var/log/pacman.log` grouped into transactions, and
//! `flatpak history` rows. Pure text in, typed rows out.

use celestina_core::text::bounded;

/// Most packages one transaction keeps; a system upgrade can touch thousands.
const MAX_PACKAGES: usize = 5000;
const FIELD_LIMIT: usize = 128;

/// What a transaction did, by its strongest change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Install,
    Upgrade,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Installed,
    Upgraded,
    Downgraded,
    Reinstalled,
    Removed,
}

/// One package line of a transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub name: String,
    pub action: Action,
    /// The version before; set for upgrades and downgrades.
    pub from: Option<String>,
    /// The version after; unset for removals.
    pub to: Option<String>,
}

/// One pacman transaction. Times are Unix seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub started: i64,
    /// `None` while the transaction runs, or when the log ends in the middle
    /// of it (a closed window, a power cut).
    pub ended: Option<i64>,
    pub kind: Kind,
    pub packages: Vec<Change>,
}

/// Reads the last `limit` transactions, oldest first. A transaction with no
/// `completed` line is read like any other; a new `started` line closes it.
#[must_use]
pub fn read(log: &str, limit: usize) -> Vec<Transaction> {
    let mut done: Vec<Transaction> = Vec::new();
    let mut open: Option<(i64, Vec<Change>)> = None;
    for line in log.lines() {
        let Some((stamp, message)) = alpm_line(line) else {
            continue;
        };
        let Some(time) = epoch(stamp) else { continue };
        match message {
            "transaction started" => {
                if let Some((started, packages)) = open.take() {
                    push(&mut done, started, None, packages);
                }
                open = Some((time, Vec::new()));
            }
            "transaction completed" => {
                if let Some((started, packages)) = open.take() {
                    push(&mut done, started, Some(time), packages);
                }
            }
            "transaction failed" => {
                if let Some((started, packages)) = open.take() {
                    push(&mut done, started, None, packages);
                }
            }
            _ => {
                if let (Some((_, packages)), Some(change)) = (open.as_mut(), change(message)) {
                    if packages.len() < MAX_PACKAGES {
                        packages.push(change);
                    }
                }
            }
        }
    }
    if let Some((started, packages)) = open {
        push(&mut done, started, None, packages);
    }
    let skip = done.len().saturating_sub(limit);
    done.drain(..skip);
    done
}

fn push(done: &mut Vec<Transaction>, started: i64, ended: Option<i64>, packages: Vec<Change>) {
    if packages.is_empty() {
        return;
    }
    let has = |action| packages.iter().any(|c| c.action == action);
    let kind = if has(Action::Upgraded) || has(Action::Downgraded) || has(Action::Reinstalled) {
        Kind::Upgrade
    } else if has(Action::Installed) {
        Kind::Install
    } else {
        Kind::Remove
    };
    done.push(Transaction {
        started,
        ended,
        kind,
        packages,
    });
}

/// `[stamp] [ALPM] message` into `(stamp, message)`; other tags are not ours.
fn alpm_line(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix('[')?;
    let (stamp, rest) = rest.split_once("] [")?;
    let message = rest.strip_prefix("ALPM] ")?;
    Some((stamp, message.trim_end()))
}

fn change(message: &str) -> Option<Change> {
    let (verb, rest) = message.split_once(' ')?;
    let action = match verb {
        "installed" => Action::Installed,
        "upgraded" => Action::Upgraded,
        "downgraded" => Action::Downgraded,
        "reinstalled" => Action::Reinstalled,
        "removed" => Action::Removed,
        _ => return None,
    };
    let (name, versions) = rest.split_once(" (")?;
    let versions = versions.strip_suffix(')')?;
    let (from, to) = match versions.split_once(" -> ") {
        Some((from, to)) => (Some(from), Some(to)),
        None if action == Action::Removed => (None, None),
        None => (None, Some(versions)),
    };
    let own = |v: &str| bounded(v, FIELD_LIMIT);
    let name = own(name);
    if name.is_empty() || name.contains(char::is_whitespace) {
        return None;
    }
    Some(Change {
        name,
        action,
        from: from.map(own),
        to: if action == Action::Removed {
            None
        } else {
            to.map(own)
        },
    })
}

/// `2026-12-20T11:35:59-0500` into Unix seconds. `None` for any other shape.
#[must_use]
pub fn epoch(stamp: &str) -> Option<i64> {
    let (date, time) = stamp.split_once('T')?;
    let mut d = date.split('-');
    let (year, month, day): (i64, i64, i64) = (
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
    );
    let clock = time.get(..8)?;
    let zone = time.get(8..)?;
    let mut t = clock.split(':');
    let (h, m, s): (i64, i64, i64) = (
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
    );
    let offset = zone_seconds(zone)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || h > 23 || m > 59 || s > 60 {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + h * 3600 + m * 60 + s - offset)
}

/// `+0100`, `-0500`, `Z` or nothing into seconds east of UTC.
pub(crate) fn zone_seconds(zone: &str) -> Option<i64> {
    if zone.is_empty() || zone == "Z" || zone == "GMT" || zone == "UTC" {
        return Some(0);
    }
    let sign = match zone.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits = zone.get(1..)?;
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m): (i64, i64) = (digits[..2].parse().ok()?, digits[2..].parse().ok()?);
    Some(sign * (h * 3600 + m * 60))
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// When the last upgrade began: input of the news filter.
#[must_use]
pub fn last_upgrade(transactions: &[Transaction]) -> Option<i64> {
    transactions
        .iter()
        .rev()
        .find(|t| t.kind == Kind::Upgrade)
        .map(|t| t.started)
}

/// One row of `flatpak history --columns=time,change,ref,branch,installation,remote`.
/// The time has no year, as flatpak prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatpakChange {
    pub time: String,
    /// `deploy install`, `deploy update`, `uninstall`...
    pub change: String,
    pub id: String,
    pub branch: String,
    pub installation: String,
    pub remote: String,
}

/// The last `limit` rows, oldest first.
#[must_use]
pub fn parse_flatpak_history(text: &str, limit: usize) -> Vec<FlatpakChange> {
    let mut rows: Vec<FlatpakChange> = text
        .lines()
        .filter_map(|line| {
            let mut cols = line.split('\t').map(|c| bounded(c.trim(), FIELD_LIMIT));
            let (time, change, id) = (cols.next()?, cols.next()?, cols.next()?);
            if time.is_empty() || change.is_empty() || id.is_empty() {
                return None;
            }
            Some(FlatpakChange {
                time,
                change,
                id,
                branch: cols.next().unwrap_or_default(),
                installation: cols.next().unwrap_or_default(),
                remote: cols.next().unwrap_or_default(),
            })
        })
        .collect();
    let skip = rows.len().saturating_sub(limit);
    rows.drain(..skip);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = include_str!("../tests/fixtures/pacman-log-tail.txt");
    const FLATPAK: &str = include_str!("../tests/fixtures/flatpak-history.txt");

    #[test]
    fn log_groups_transactions() {
        let txs = read(LOG, 500);
        assert_eq!(txs.len(), 3, "{txs:#?}");
        assert_eq!(txs[0].kind, Kind::Remove);
        assert_eq!(txs[0].packages.len(), 5);
        assert_eq!(txs[0].packages[0].name, "verdict");
        assert_eq!(txs[0].packages[0].to, None);
        assert_eq!(txs[2].kind, Kind::Install);
        assert_eq!(txs[2].packages[1].to.as_deref(), Some("158.0.7-2"));
        let ended = txs[0].ended.expect("completed");
        assert_eq!(ended, txs[0].started);
        assert_eq!(txs[0].started, 1_797_784_559);
        assert_eq!(read(LOG, 2).len(), 2);
        assert_eq!(read(LOG, 0).len(), 0);
    }

    #[test]
    fn log_reads_a_transaction_without_window() {
        let log = "[2026-12-20T14:23:34-0500] [ALPM] transaction started\n\
[2026-12-20T14:23:35-0500] [ALPM] upgraded zlib (1.3-1 -> 1.4-1)\n\
[2026-12-20T14:23:36-0500] [ALPM] transaction started\n\
[2026-12-20T14:23:37-0500] [ALPM] installed cef (158.0.7-2)\n";
        let txs = read(log, 500);
        assert_eq!(txs.len(), 2);
        assert_eq!(txs[0].ended, None);
        assert_eq!(txs[0].kind, Kind::Upgrade);
        assert_eq!(txs[0].packages[0].from.as_deref(), Some("1.3-1"));
        assert_eq!(txs[0].packages[0].to.as_deref(), Some("1.4-1"));
        assert_eq!(txs[1].ended, None);
        assert_eq!(txs[1].kind, Kind::Install);
        assert_eq!(last_upgrade(&txs), Some(txs[0].started));
    }

    #[test]
    fn log_ignores_noise_and_empty_transactions() {
        let log = "garbage\n[2026-12-20T14:23:34-0500] [ALPM] transaction started\n\
[2026-12-20T14:23:34-0500] [ALPM] transaction completed\n\
[bad] [ALPM] installed x (1)\n[2026-12-20T14:23:34-0500] [PACMAN] installed y (1)\n";
        assert!(read(log, 500).is_empty());
    }

    #[test]
    fn epoch_handles_zones() {
        assert_eq!(epoch("1970-01-01T00:00:00+0000"), Some(0));
        assert_eq!(epoch("1970-01-01T01:00:00+0100"), Some(0));
        assert_eq!(epoch("2026-12-20T11:35:59-0500"), Some(1_797_784_559));
        assert_eq!(epoch("2026-13-20T11:35:59-0500"), None);
        assert_eq!(epoch("nonsense"), None);
    }

    #[test]
    fn flatpak_history_keeps_the_last_rows() {
        let rows = parse_flatpak_history(FLATPAK, 500);
        assert!(rows.len() >= 10);
        assert_eq!(rows[0].change, "deploy update");
        assert_eq!(rows[0].id, "one.ablaze.floorp.Locale");
        assert_eq!(rows[0].remote, "flathub");
        assert_eq!(parse_flatpak_history(FLATPAK, 3).len(), 3);
    }
}
