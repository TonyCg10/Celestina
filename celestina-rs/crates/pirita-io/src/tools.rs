//! Which host tools Pirita can use, found on `PATH` once.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use pirita_core::launch::HostTools;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tools {
    pub cabextract: Option<PathBuf>,
    pub unzip: Option<PathBuf>,
    pub sevenz: Option<PathBuf>,
    pub curl: Option<PathBuf>,
    pub tar: Option<PathBuf>,
    pub wine: Option<PathBuf>,
    pub gamescope: Option<PathBuf>,
    pub gamemoderun: Option<PathBuf>,
    pub mangohud: Option<PathBuf>,
    pub bash: Option<PathBuf>,
    /// Every isolated Wine process starts inside it.
    pub bwrap: Option<PathBuf>,
    /// Lets gamemode reach its D-Bus name from inside a sandbox.
    pub dbus_proxy: Option<PathBuf>,
}

impl Tools {
    /// The wrappers a launch may put before Wine.
    pub fn launch(&self) -> HostTools {
        HostTools {
            gamescope: self.gamescope.clone(),
            gamemoderun: self.gamemoderun.clone(),
            mangohud: self.mangohud.clone(),
        }
    }

    /// The tools a download or a dependency needs that are not installed.
    /// `wine`, the wrappers and the D-Bus proxy are optional and never listed.
    pub fn missing(&self) -> Vec<&'static str> {
        [
            ("cabextract", &self.cabextract),
            ("unzip", &self.unzip),
            ("7z", &self.sevenz),
            ("curl", &self.curl),
            ("tar", &self.tar),
            ("bash", &self.bash),
            ("bwrap", &self.bwrap),
        ]
        .into_iter()
        .filter(|(_, found)| found.is_none())
        .map(|(name, _)| name)
        .collect()
    }
}

/// Looks every tool up in `path` (the value of `$PATH`).
pub fn check(path: &OsStr) -> Tools {
    let find = |name: &str| which(path, name);
    Tools {
        cabextract: find("cabextract"),
        unzip: find("unzip"),
        sevenz: find("7z"),
        curl: find("curl"),
        tar: find("tar"),
        wine: find("wine"),
        gamescope: find("gamescope"),
        gamemoderun: find("gamemoderun"),
        mangohud: find("mangohud"),
        bash: find("bash"),
        bwrap: find("bwrap"),
        dbus_proxy: find("xdg-dbus-proxy"),
    }
}

/// The first executable file called `name` in `path`.
pub fn which(path: &OsStr, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|data| data.is_file() && data.permissions().mode() & 0o111 != 0)
}
