//! Which apps arrived in the tray's published list (CEL-D-034): an `Id` that
//! was not there before. The apps already there when the shell starts are not
//! arrivals, nor is one that left a moment ago (an app that registers again,
//! a watcher that restarts).

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use super::model::{ItemId, TrayItem};

/// After the first list, how long every app counts as already there.
pub const STARTUP_QUIET: Duration = Duration::from_secs(10);
/// How long after leaving an app comes back unannounced.
pub const REJOIN_QUIET: Duration = Duration::from_secs(10);
/// The most departures remembered.
const MAX_LEFT: usize = 64;

/// The `Id`s of the last list and the ones that left lately.
#[derive(Debug, Default)]
pub struct Arrivals {
    /// When the first list came.
    since: Option<Instant>,
    present: HashSet<String>,
    left: Vec<(String, Instant)>,
}

impl Arrivals {
    /// Takes in the list `items` as published at `now`: the items, in its
    /// order and one per `Id`, whose app arrived. An item without an `Id`
    /// never arrives, since `bar.tray_hidden` cannot name it.
    pub fn take(&mut self, items: &[TrayItem], now: Instant) -> Vec<ItemId> {
        let since = *self.since.get_or_insert(now);
        let quiet = now.saturating_duration_since(since) < STARTUP_QUIET;
        self.left
            .retain(|(_, at)| now.saturating_duration_since(*at) < REJOIN_QUIET);
        let mut present = HashSet::new();
        let mut arrived = Vec::new();
        for item in items.iter().filter(|i| !i.sni_id.is_empty()) {
            if !present.insert(item.sni_id.clone()) {
                continue;
            }
            let known = self.present.contains(&item.sni_id)
                || self.left.iter().any(|(id, _)| *id == item.sni_id);
            if !quiet && !known {
                arrived.push(item.id.clone());
            }
        }
        let gone: Vec<String> = self.present.difference(&present).cloned().collect();
        self.left.extend(gone.into_iter().map(|id| (id, now)));
        let over = self.left.len().saturating_sub(MAX_LEFT);
        self.left.drain(..over);
        self.present = present;
        arrived
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(n: u32, sni: &str) -> TrayItem {
        TrayItem {
            id: ItemId {
                bus_name: format!(":1.{n}"),
                path: "/StatusNotifierItem".to_owned(),
            },
            sni_id: sni.to_owned(),
            ..TrayItem::default()
        }
    }

    fn ids(items: &[TrayItem]) -> Vec<ItemId> {
        items.iter().map(|i| i.id.clone()).collect()
    }

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// A watcher whose quiet start, over an empty tray, is over.
    fn settled() -> (Arrivals, Instant) {
        let t0 = Instant::now();
        let mut arrivals = Arrivals::default();
        assert!(arrivals.take(&[], t0).is_empty());
        (arrivals, t0 + s(20))
    }

    #[test]
    fn nothing_arrives_in_the_first_ten_seconds() {
        let t0 = Instant::now();
        let mut arrivals = Arrivals::default();
        assert!(arrivals.take(&[item(1, "steam")], t0).is_empty());
        let two = [item(1, "steam"), item(2, "zap")];
        assert!(arrivals.take(&two, t0 + s(9)).is_empty());
        // Neither arrives later: both are already there.
        assert!(arrivals.take(&two, t0 + s(30)).is_empty());
    }

    #[test]
    fn a_new_app_arrives_once() {
        let (mut arrivals, t) = settled();
        let one = [item(1, "steam")];
        assert_eq!(arrivals.take(&one, t), ids(&one));
        assert!(arrivals.take(&one, t + s(1)).is_empty());
    }

    #[test]
    fn two_apps_arrive_in_the_lists_order_and_one_id_once() {
        let (mut arrivals, t) = settled();
        let list = [item(1, "steam"), item(2, "zap"), item(3, "steam")];
        assert_eq!(arrivals.take(&list, t), ids(&list[..2]));
    }

    #[test]
    fn an_app_that_returns_within_ten_seconds_is_quiet() {
        let (mut arrivals, t) = settled();
        arrivals.take(&[item(1, "steam")], t);
        arrivals.take(&[], t + s(1));
        // Another connection, the same app.
        assert!(arrivals.take(&[item(2, "steam")], t + s(10)).is_empty());
        arrivals.take(&[], t + s(20));
        let back = [item(3, "steam")];
        assert_eq!(arrivals.take(&back, t + s(31)), ids(&back));
    }

    #[test]
    fn an_app_without_an_id_never_arrives() {
        let (mut arrivals, t) = settled();
        assert!(arrivals.take(&[item(1, "")], t).is_empty());
    }

    #[test]
    fn the_departures_remembered_are_bounded() {
        let (mut arrivals, t) = settled();
        let many: Vec<TrayItem> = (0..100).map(|n| item(n, &format!("app{n}"))).collect();
        arrivals.take(&many, t);
        arrivals.take(&[], t + s(1));
        assert!(arrivals.left.len() <= MAX_LEFT);
    }
}
