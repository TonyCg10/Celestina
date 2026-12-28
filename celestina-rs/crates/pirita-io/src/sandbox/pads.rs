//! Xbox mode's other half: while Turmalina's virtual Xbox 360 pad exists, a
//! sandbox does not get the DualSense's nodes, so a game reads one pad only.

use std::path::{Path, PathBuf};

use celestina_core::atomic_file;

const VIRTUAL_IDS: (u16, u16) = (0x045e, 0x028e);
/// What `turmalinad` names its virtual pad; a Bluetooth DualSense also lives
/// under `/sys/devices/virtual`, so the path tells nothing.
const VIRTUAL_NAME: &str = "Turmalina";
const SONY: u16 = 0x054c;
const DUALSENSE: [u16; 2] = [0x0ce6, 0x0df2];
const ATTR_MAX: u64 = 4096;
const ENTRIES_MAX: usize = 1024;

/// `found` without the DualSense's nodes, when the virtual pad is there.
pub(super) fn hidden(found: Vec<PathBuf>, sys: &Path) -> Vec<PathBuf> {
    let has_virtual = found
        .iter()
        .any(|node| event_device(node, sys).is_some_and(|device| is_virtual(&device)));
    if !has_virtual {
        return found;
    }
    found
        .into_iter()
        .filter(|node| {
            let ids = event_device(node, sys)
                .and_then(|device| ids(&device))
                .or_else(|| hid_ids(node, sys));
            !ids.is_some_and(|(vendor, product)| vendor == SONY && DUALSENSE.contains(&product))
        })
        .collect()
}

fn is_virtual(device: &Path) -> bool {
    ids(device) == Some(VIRTUAL_IDS)
        && attr(&device.join("name")).is_some_and(|n| n.contains(VIRTUAL_NAME))
}

/// Whether Turmalina's virtual pad is there, as [`hidden`] would see it.
pub(crate) fn virtual_present(sys: &Path) -> bool {
    std::fs::read_dir(sys.join("class/input")).is_ok_and(|entries| {
        entries.flatten().take(ENTRIES_MAX).any(|entry| {
            entry.file_name().to_string_lossy().starts_with("event")
                && is_virtual(&entry.path().join("device"))
        })
    })
}

fn node_name<'a>(node: &'a Path, prefix: &str) -> Option<&'a str> {
    node.file_name()?.to_str().filter(|n| n.starts_with(prefix))
}

fn event_device(node: &Path, sys: &Path) -> Option<PathBuf> {
    let name = node_name(node, "event")?;
    Some(sys.join("class/input").join(name).join("device"))
}

fn ids(device: &Path) -> Option<(u16, u16)> {
    let id = |name| u16::from_str_radix(&attr(&device.join("id").join(name))?, 16).ok();
    Some((id("vendor")?, id("product")?))
}

/// The ids of a `hidraw` node, from its `HID_ID=<bus>:<vendor>:<product>`.
fn hid_ids(node: &Path, sys: &Path) -> Option<(u16, u16)> {
    let name = node_name(node, "hidraw")?;
    let uevent = attr(&sys.join("class/hidraw").join(name).join("device/uevent"))?;
    let line = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut parts = line.split(':').skip(1);
    let mut next = || u32::from_str_radix(parts.next()?, 16).ok()?.try_into().ok();
    Some((next()?, next()?))
}

fn attr(path: &Path) -> Option<String> {
    let bytes = atomic_file::read_bounded(path, ATTR_MAX).ok()??;
    String::from_utf8(bytes).ok().map(|s| s.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Tree(PathBuf);

    impl Tree {
        fn new(tag: &str) -> Tree {
            let dir =
                std::env::temp_dir().join(format!("pirita-pads-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Tree(dir)
        }

        fn event(&self, n: u32, vendor: &str, product: &str, name: &str) -> PathBuf {
            let device = self.0.join(format!("class/input/event{n}/device"));
            let _ = fs::create_dir_all(device.join("id"));
            let _ = fs::write(device.join("id/vendor"), format!("{vendor}\n"));
            let _ = fs::write(device.join("id/product"), format!("{product}\n"));
            let _ = fs::write(device.join("name"), format!("{name}\n"));
            PathBuf::from(format!("/dev/input/event{n}"))
        }

        fn hidraw(&self, n: u32, hid_id: &str) -> PathBuf {
            let device = self.0.join(format!("class/hidraw/hidraw{n}/device"));
            let _ = fs::create_dir_all(&device);
            let _ = fs::write(
                device.join("uevent"),
                format!("DRIVER=x\nHID_ID={hid_id}\n"),
            );
            PathBuf::from(format!("/dev/hidraw{n}"))
        }

        /// A DualSense over USB and another over Bluetooth, and a mouse.
        fn real(&self) -> Vec<PathBuf> {
            vec![
                PathBuf::from("/dev/dri"),
                self.event(1, "046d", "c548", "Logitech mouse"),
                self.event(2, "054c", "0ce6", "DualSense Wireless Controller"),
                self.event(3, "054c", "0df2", "DualSense Edge Touchpad"),
                self.hidraw(0, "0003:0000054C:00000CE6"),
                self.hidraw(1, "0005:0000054C:00000DF2"),
                self.hidraw(2, "0003:0000046D:0000C548"),
            ]
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn without_the_virtual_pad_nothing_is_hidden() {
        let tree = Tree::new("none");
        let found = tree.real();
        assert_eq!(hidden(found.clone(), &tree.0), found);
    }

    #[test]
    fn real_nodes_are_hidden_usb_and_bluetooth() {
        let tree = Tree::new("virtual");
        let mut found = tree.real();
        let pad = tree.event(9, "045e", "028e", "Turmalina Xbox 360 pad");
        found.push(pad.clone());
        let left: Vec<PathBuf> = ["/dev/dri", "/dev/input/event1", "/dev/hidraw2"]
            .map(PathBuf::from)
            .into_iter()
            .chain([pad])
            .collect();
        assert_eq!(hidden(found, &tree.0), left);
    }

    #[test]
    fn another_xbox_pad_hides_nothing() {
        let tree = Tree::new("other");
        let mut found = tree.real();
        found.push(tree.event(9, "045e", "028e", "Microsoft X-Box 360 pad"));
        assert_eq!(hidden(found.clone(), &tree.0), found);
    }
}
