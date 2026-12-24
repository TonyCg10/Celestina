//! Batteries the kernel publishes under `<sys>/class/power_supply`, keyed by
//! the Bluetooth address in the supply's name or by its HID device.

use std::path::Path;

use super::attr;

/// Which device a supply belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    /// A lowercase Bluetooth address taken from the supply's name.
    Address(String),
    /// The HID device directory the supply's `device` link reaches, such as
    /// `0003:054C:0CE6.0004`.
    Hid(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Supply {
    pub(crate) owner: Owner,
    pub(crate) percent: u8,
    pub(crate) charging: bool,
}

const SCAN_MAX: usize = 64;

/// Every device-scoped battery (the machine's own battery is left out).
pub(crate) fn read(sys_root: &Path) -> Vec<Supply> {
    let Ok(entries) = std::fs::read_dir(sys_root.join("class/power_supply")) else {
        return Vec::new();
    };
    let mut out: Vec<Supply> = entries
        .flatten()
        .take(SCAN_MAX)
        .filter_map(|entry| supply(&entry.path(), &entry.file_name().to_string_lossy()))
        .collect();
    out.sort_by(|a, b| format!("{:?}", a.owner).cmp(&format!("{:?}", b.owner)));
    out
}

fn supply(dir: &Path, name: &str) -> Option<Supply> {
    if attr(&dir.join("scope")).as_deref() != Some("Device") {
        return None;
    }
    let percent = attr(&dir.join("capacity"))?.parse::<u8>().ok()?.min(100);
    let charging = matches!(
        attr(&dir.join("status")).as_deref(),
        Some("Charging") | Some("Full")
    );
    let owner = match address_in(name) {
        Some(address) => Owner::Address(address),
        None => Owner::Hid(
            std::fs::canonicalize(dir.join("device"))
                .ok()?
                .file_name()?
                .to_string_lossy()
                .into_owned(),
        ),
    };
    Some(Supply {
        owner,
        percent,
        charging,
    })
}

/// The first `xx:xx:xx:xx:xx:xx` in `name`, lowercased
/// (`ps-controller-battery-a0:b1:…`, `hid-a0:b1:…-battery`).
fn address_in(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    (0..bytes.len().saturating_sub(16)).find_map(|start| {
        let candidate = name.get(start..start + 17)?;
        let ok = candidate.bytes().enumerate().all(|(i, b)| {
            if i % 3 == 2 {
                b == b':'
            } else {
                b.is_ascii_hexdigit()
            }
        });
        ok.then(|| candidate.to_ascii_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::hidraw::tests::Tree;
    use std::fs;
    use std::io;

    fn add(sys: &Path, name: &str, scope: &str, capacity: &str, status: &str) -> io::Result<()> {
        let dir = sys.join("class/power_supply").join(name);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("scope"), format!("{scope}\n"))?;
        fs::write(dir.join("capacity"), format!("{capacity}\n"))?;
        fs::write(dir.join("status"), format!("{status}\n"))
    }

    #[test]
    fn battery_from_power_supply() -> io::Result<()> {
        let tree = Tree::new("power");
        let sys = tree.0.join("sys");
        add(
            &sys,
            "ps-controller-battery-A0:B1:C2:D3:E4:F5",
            "Device",
            "60",
            "Discharging",
        )?;
        add(&sys, "BAT0", "System", "90", "Charging")?;
        add(&sys, "hidpp_battery_0", "Device", "70", "Charging")?;
        let hid = sys.join("devices/x/0003:046D:4082.0005");
        fs::create_dir_all(&hid)?;
        std::os::unix::fs::symlink(&hid, sys.join("class/power_supply/hidpp_battery_0/device"))?;
        let supplies = read(&sys);
        assert_eq!(
            supplies,
            vec![
                Supply {
                    owner: Owner::Address("a0:b1:c2:d3:e4:f5".into()),
                    percent: 60,
                    charging: false
                },
                Supply {
                    owner: Owner::Hid("0003:046D:4082.0005".into()),
                    percent: 70,
                    charging: true
                },
            ]
        );
        Ok(())
    }
}
