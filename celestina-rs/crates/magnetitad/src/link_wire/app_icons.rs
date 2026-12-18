//! The phone's app icons for the mirror's app picker: which packages to ask
//! for, one batch in flight per phone, and a bounded in-memory cache by
//! package and `versionCode`. The bytes come from the phone and are held only
//! when they are a small PNG for a package that was asked for.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use magnetita_proto::bound::MAX_APP_ICONS;
use magnetita_proto::phone::app_icons::{is_icon_png, AppIcons, AppIconsRequest, AppVersion};

use crate::lock::LockOk;
use crate::mirror::adb::proto::is_package;

/// Most packages one listing asks icons for.
const MAX_WANTED: usize = 1024;
/// Most icons held, and their total size: the phone chooses the bytes.
const MAX_HELD: usize = 1024;
const MAX_HELD_BYTES: usize = 16 << 20;
/// How long a batch may stay unanswered before the next is sent: a phone
/// that does not answer must not stall the listing for good.
const BATCH_WAIT: Duration = Duration::from_secs(15);
/// Most entries one `Mirror1.AppIcons` call may name.
pub(crate) const MAX_KNOWN: usize = 2048;

struct Held {
    version: u64,
    png: Vec<u8>,
    /// Counts up on every use; the smallest is evicted first.
    used: u64,
}

/// One phone's walk through the wanted list.
struct Run {
    generation: u64,
    next: usize,
    in_flight: Option<(Vec<String>, Instant)>,
}

#[derive(Default)]
struct State {
    generation: u64,
    wanted: Vec<String>,
    held: HashMap<String, Held>,
    bytes: usize,
    clock: u64,
    runs: HashMap<String, Run>,
}

/// The daemon's icons: filled from the phone's replies, read by `Mirror1`.
#[derive(Default)]
pub(crate) struct AppIconStore {
    state: Mutex<State>,
}

impl AppIconStore {
    /// A new listing wants these packages' icons; names that are not Android
    /// packages are dropped.
    pub(crate) fn want(&self, packages: impl IntoIterator<Item = String>) {
        let mut state = self.state.lock_ok();
        let mut wanted: Vec<String> = Vec::new();
        for package in packages {
            if wanted.len() < MAX_WANTED && is_package(&package) && !wanted.contains(&package) {
                wanted.push(package);
            }
        }
        state.generation += 1;
        state.wanted = wanted;
    }

    /// The next batch for the phone `device`, if the wanted list has more and
    /// none is in flight.
    pub(crate) fn next_request(&self, device: &str, now: Instant) -> Option<AppIconsRequest> {
        let mut state = self.state.lock_ok();
        let generation = state.generation;
        let mut run = state.runs.remove(device).unwrap_or(Run {
            generation,
            next: 0,
            in_flight: None,
        });
        if run.generation != generation {
            run = Run {
                generation,
                next: 0,
                in_flight: None,
            };
        }
        let waiting = run
            .in_flight
            .as_ref()
            .is_some_and(|(_, sent)| now.saturating_duration_since(*sent) < BATCH_WAIT);
        let request = if waiting {
            None
        } else {
            let end = (run.next + MAX_APP_ICONS).min(state.wanted.len());
            let batch: Vec<String> = state.wanted.get(run.next..end).unwrap_or(&[]).to_vec();
            run.in_flight = None;
            if batch.is_empty() {
                None
            } else {
                run.next = end;
                let apps = batch
                    .iter()
                    .map(|package| AppVersion {
                        package: package.clone(),
                        version_code: state.held.get(package).map_or(0, |held| held.version),
                    })
                    .collect();
                run.in_flight = Some((batch, now));
                Some(AppIconsRequest { apps })
            }
        };
        state.runs.insert(device.to_owned(), run);
        request
    }

    /// Takes the phone `device`'s reply to its batch in flight; true when an
    /// icon was stored or replaced. A reply nobody asked for, and any entry
    /// that is not a small PNG of a package in the batch, is dropped.
    pub(crate) fn receive(&self, device: &str, reply: AppIcons) -> bool {
        let mut state = self.state.lock_ok();
        let Some((batch, _)) = state
            .runs
            .get_mut(device)
            .and_then(|run| run.in_flight.take())
        else {
            return false;
        };
        let mut changed = false;
        for entry in reply.entries {
            let fresh = state
                .held
                .get(&entry.package)
                .is_none_or(|held| held.version != entry.version_code);
            if entry.version_code == 0
                || !fresh
                || !batch.contains(&entry.package)
                || !is_icon_png(&entry.png)
            {
                continue;
            }
            state.insert(entry.package, entry.version_code, entry.png);
            changed = true;
        }
        changed
    }

    /// The icons whose version differs from the one `known` names for their
    /// package (0 or absent for none); a package not in `known` is skipped.
    pub(crate) fn newer(&self, known: &HashMap<String, u64>) -> Vec<(String, u64, Vec<u8>)> {
        let mut state = self.state.lock_ok();
        let mut out = Vec::new();
        let mut used = Vec::new();
        for (package, have) in known.iter().take(MAX_KNOWN) {
            if let Some(held) = state.held.get(package).filter(|h| h.version != *have) {
                out.push((package.clone(), held.version, held.png.clone()));
                used.push(package.clone());
            }
        }
        for package in used {
            state.clock += 1;
            let clock = state.clock;
            if let Some(held) = state.held.get_mut(&package) {
                held.used = clock;
            }
        }
        out
    }

    /// The phone `device` is gone: its walk and its batch go with it.
    pub(crate) fn forget_device(&self, device: &str) {
        self.state.lock_ok().runs.remove(device);
    }
}

impl State {
    fn insert(&mut self, package: String, version: u64, png: Vec<u8>) {
        self.clock += 1;
        if let Some(old) = self.held.remove(&package) {
            self.bytes -= old.png.len();
        }
        self.bytes += png.len();
        self.held.insert(
            package,
            Held {
                version,
                png,
                used: self.clock,
            },
        );
        while self.held.len() > MAX_HELD || self.bytes > MAX_HELD_BYTES {
            let Some(oldest) = self
                .held
                .iter()
                .min_by_key(|(_, held)| held.used)
                .map(|(package, _)| package.clone())
            else {
                break;
            };
            if let Some(gone) = self.held.remove(&oldest) {
                self.bytes -= gone.png.len();
            }
        }
    }
}

static STORE: LazyLock<AppIconStore> = LazyLock::new(AppIconStore::default);

/// The daemon's one store.
pub(crate) fn store() -> &'static AppIconStore {
    &STORE
}

#[cfg(test)]
mod tests {
    use super::*;
    use magnetita_proto::phone::app_icons::AppIcon;

    fn png() -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        png.extend_from_slice(&96u32.to_be_bytes());
        png.extend_from_slice(&96u32.to_be_bytes());
        png
    }

    fn packages(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("org.example.app{i}")).collect()
    }

    fn reply(package: &str, version: u64, png: Vec<u8>) -> AppIcons {
        AppIcons {
            entries: vec![AppIcon {
                package: package.into(),
                version_code: version,
                png,
            }],
        }
    }

    #[test]
    fn a_listing_is_asked_in_batches_one_in_flight() {
        let store = AppIconStore::default();
        store.want(packages(20));
        let now = Instant::now();
        let first = store.next_request("phone", now).unwrap();
        assert_eq!(first.apps.len(), MAX_APP_ICONS);
        assert!(first.apps.iter().all(|a| a.version_code == 0));
        // Nothing more until the phone answers or the wait ends.
        assert!(store.next_request("phone", now).is_none());
        let later = now + BATCH_WAIT;
        assert_eq!(store.next_request("phone", later).unwrap().apps.len(), 8);
        // A reply frees the next batch at once.
        store.receive("phone", AppIcons { entries: vec![] });
        let last = store.next_request("phone", later).unwrap();
        assert_eq!(last.apps.len(), 4);
        store.receive("phone", AppIcons { entries: vec![] });
        assert!(store.next_request("phone", later).is_none());
        // Another phone walks the list from its start.
        assert_eq!(store.next_request("other", later).unwrap().apps.len(), 8);
        // A new listing restarts the walk.
        store.want(packages(3));
        assert_eq!(store.next_request("phone", later).unwrap().apps.len(), 3);
    }

    #[test]
    fn hostile_names_are_not_wanted() {
        let store = AppIconStore::default();
        store.want(["../../etc/passwd", "no_dot", "a.b", "a.b", ""].map(String::from));
        let ask = store.next_request("p", Instant::now()).unwrap();
        assert_eq!(ask.apps.len(), 1);
        assert_eq!(ask.apps[0].package, "a.b");
    }

    #[test]
    fn only_a_small_png_of_an_asked_package_is_kept() {
        let store = AppIconStore::default();
        store.want(packages(2));
        let now = Instant::now();
        store.next_request("p", now);
        let mut mixed = reply("org.example.app0", 5, png());
        mixed.entries.push(AppIcon {
            package: "org.example.app1".into(),
            version_code: 5,
            png: b"<html>not a png</html>".to_vec(),
        });
        mixed.entries.push(AppIcon {
            package: "org.example.unasked".into(),
            version_code: 5,
            png: png(),
        });
        assert!(store.receive("p", mixed));
        let known = HashMap::from([
            ("org.example.app0".to_owned(), 0),
            ("org.example.app1".to_owned(), 0),
            ("org.example.unasked".to_owned(), 0),
        ]);
        let got = store.newer(&known);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].0.as_str(), got[0].1), ("org.example.app0", 5));
        // A reply with no batch in flight changes nothing.
        assert!(!store.receive("p", reply("org.example.app1", 1, png())));
        // The window already holding version 5 is told nothing.
        let current = HashMap::from([("org.example.app0".to_owned(), 5)]);
        assert!(store.newer(&current).is_empty());
    }

    #[test]
    fn a_held_version_is_sent_back_to_the_phone_and_an_unchanged_reply_keeps_it() {
        let store = AppIconStore::default();
        store.want(packages(1));
        let now = Instant::now();
        store.next_request("p", now);
        assert!(store.receive("p", reply("org.example.app0", 3, png())));
        store.want(packages(1));
        let ask = store.next_request("p", now).unwrap();
        assert_eq!(ask.apps[0].version_code, 3);
        // The phone says "unchanged": same version, no bytes.
        assert!(!store.receive("p", reply("org.example.app0", 3, Vec::new())));
        let known = HashMap::from([("org.example.app0".to_owned(), 0)]);
        assert_eq!(store.newer(&known).len(), 1);
    }

    #[test]
    fn the_cache_is_bounded() {
        let mut state = State::default();
        for i in 0..MAX_HELD + 10 {
            state.insert(format!("org.example.app{i}"), 1, png());
        }
        assert_eq!(state.held.len(), MAX_HELD);
        assert!(!state.held.contains_key("org.example.app0"));
        assert!(state
            .held
            .contains_key(&format!("org.example.app{}", MAX_HELD + 9)));
        let mut big = State::default();
        for i in 0..5 {
            let mut heavy = png();
            heavy.resize(60 * 1024, 0);
            big.insert(format!("org.example.big{i}"), 1, heavy);
        }
        assert!(big.bytes <= MAX_HELD_BYTES);
        assert_eq!(
            big.bytes,
            big.held.values().map(|h| h.png.len()).sum::<usize>()
        );
    }
}
