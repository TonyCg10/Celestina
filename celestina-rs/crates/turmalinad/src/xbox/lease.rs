//! Xbox mode leases: who asks, for how long, for one pad. The newest lease wins
//! over the stored value; with none left the stored value applies again.

use std::collections::BTreeMap;

use turmalina_core::DeviceId;

/// Most holders of one pad at once.
const MAX_HOLDERS: usize = 16;

/// Leases per pad, oldest first. A holder is a bus unique name.
#[derive(Default)]
pub(crate) struct Leases {
    held: BTreeMap<DeviceId, Vec<(String, bool)>>,
}

impl Leases {
    /// Records `holder`'s wish as the newest one. `false` when the pad has no
    /// room for another holder.
    pub(crate) fn lease(&mut self, device: &DeviceId, holder: &str, on: bool) -> bool {
        let list = self.held.entry(device.clone()).or_default();
        list.retain(|(h, _)| h != holder);
        if list.len() >= MAX_HOLDERS {
            return false;
        }
        list.push((holder.to_owned(), on));
        true
    }

    /// Whether `holder` had a lease on `device`.
    pub(crate) fn release(&mut self, device: &DeviceId, holder: &str) -> bool {
        let Some(list) = self.held.get_mut(device) else {
            return false;
        };
        let before = list.len();
        list.retain(|(h, _)| h != holder);
        let released = list.len() != before;
        if list.is_empty() {
            self.held.remove(device);
        }
        released
    }

    /// Releases everything `holder` had and names the pads it touched.
    pub(crate) fn drop_holder(&mut self, holder: &str) -> Vec<DeviceId> {
        let touched: Vec<DeviceId> = self
            .held
            .iter()
            .filter(|(_, list)| list.iter().any(|(h, _)| h == holder))
            .map(|(device, _)| device.clone())
            .collect();
        for device in &touched {
            self.release(device, holder);
        }
        touched
    }

    pub(crate) fn leased(&self, device: &DeviceId) -> bool {
        self.held.contains_key(device)
    }

    pub(crate) fn effective(&self, device: &DeviceId, stored: bool) -> bool {
        self.held
            .get(device)
            .and_then(|list| list.last())
            .map_or(stored, |(_, on)| *on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad() -> DeviceId {
        DeviceId::usb(0x054c, 0x0ce6, None)
    }

    #[test]
    fn the_newest_holder_wins_and_the_one_before_returns() {
        let mut leases = Leases::default();
        assert!(!leases.effective(&pad(), false));
        assert!(leases.lease(&pad(), ":1.1", true));
        assert!(leases.lease(&pad(), ":1.2", false));
        assert!(!leases.effective(&pad(), true));
        assert!(leases.release(&pad(), ":1.2"));
        assert!(leases.effective(&pad(), false));
        assert!(leases.release(&pad(), ":1.1"));
        assert!(!leases.leased(&pad()));
        assert!(leases.effective(&pad(), true));
        assert!(!leases.release(&pad(), ":1.1"));
    }

    #[test]
    fn a_holder_that_asks_again_is_the_newest_and_counts_once() {
        let mut leases = Leases::default();
        leases.lease(&pad(), ":1.1", true);
        leases.lease(&pad(), ":1.2", false);
        leases.lease(&pad(), ":1.1", true);
        assert!(leases.effective(&pad(), false));
        leases.release(&pad(), ":1.1");
        assert!(!leases.effective(&pad(), true));
    }

    #[test]
    fn a_holder_that_leaves_releases_every_pad() {
        let mut leases = Leases::default();
        let edge = DeviceId::usb(0x054c, 0x0df2, None);
        leases.lease(&pad(), ":1.1", true);
        leases.lease(&edge, ":1.1", true);
        leases.lease(&edge, ":1.2", true);
        assert_eq!(leases.drop_holder(":1.1"), vec![pad(), edge.clone()]);
        assert!(!leases.leased(&pad()) && leases.leased(&edge));
        assert!(leases.drop_holder(":1.9").is_empty());
    }

    #[test]
    fn holders_are_bounded() {
        let mut leases = Leases::default();
        for n in 0..MAX_HOLDERS {
            assert!(leases.lease(&pad(), &format!(":1.{n}"), true));
        }
        assert!(!leases.lease(&pad(), ":2.0", true));
        assert!(leases.lease(&pad(), ":1.0", false));
    }
}
