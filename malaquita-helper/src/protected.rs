//! The protected set: packages no Malaquita operation may remove, checked on
//! the resolved removal list after libalpm prepares the transaction.

use std::collections::BTreeSet;

/// Always protected, besides every HoldPkg and the running kernel's package.
pub const ALWAYS: [&str; 8] = [
    "base",
    "pacman",
    "glibc",
    "systemd",
    "sudo",
    "polkit",
    "linux-api-headers",
    "malaquita-helper",
];

/// The protected names for this run.
#[must_use]
pub fn set(hold_pkgs: &[String], kernel_owners: &[String]) -> BTreeSet<String> {
    ALWAYS
        .iter()
        .map(|name| (*name).to_owned())
        .chain(hold_pkgs.iter().cloned())
        .chain(kernel_owners.iter().cloned())
        .collect()
}

/// The protected names in a resolved removal list, sorted and unique.
#[must_use]
pub fn hits(remove: &[String], protected: &BTreeSet<String>) -> Vec<String> {
    remove
        .iter()
        .filter(|name| protected.contains(*name))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The running kernel's module directory as libalpm lists it in a package's
/// files (`usr/lib/modules/<release>/`). `None` for a release that could not
/// be a single path component.
#[must_use]
pub fn kernel_modules_dir(release: &str) -> Option<String> {
    let ok = !release.is_empty()
        && release.len() <= 64
        && release != "."
        && release != ".."
        && release.bytes().all(|b| b.is_ascii_graphic() && b != b'/');
    ok.then(|| format!("usr/lib/modules/{release}/"))
}

/// The release of the running kernel (`uname -r`).
#[must_use]
pub fn running_release() -> String {
    rustix::system::uname()
        .release()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_pkgs_and_the_kernel_join_the_fixed_list() {
        let protected = set(&["foo".into()], &["linux-cachyos".into()]);
        for name in ALWAYS.iter().copied().chain(["foo", "linux-cachyos"]) {
            assert!(protected.contains(name), "{name}");
        }
        let remove = vec![
            "firefox".into(),
            "systemd".into(),
            "linux-cachyos".into(),
            "systemd".into(),
        ];
        assert_eq!(hits(&remove, &protected), ["linux-cachyos", "systemd"]);
    }

    #[test]
    fn kernel_dir_refuses_path_tricks() {
        assert_eq!(
            kernel_modules_dir("6.18.2-2-cachyos").as_deref(),
            Some("usr/lib/modules/6.18.2-2-cachyos/")
        );
        for bad in ["", ".", "..", "a/b", "a b", &"x".repeat(65)] {
            assert_eq!(kernel_modules_dir(bad), None, "{bad:?}");
        }
    }
}
