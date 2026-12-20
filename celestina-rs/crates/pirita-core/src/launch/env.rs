//! The launch environment: the host variables a game may inherit, the Wine
//! variables of a prefix and runner, and an ordered map where the person's
//! own variables win over every default.

use std::path::Path;

use super::RunnerLayout;

/// The only host variables a launch inherits; everything else is dropped.
pub const INHERITED: &[&str] = &[
    "DBUS_SESSION_BUS_ADDRESS",
    "DISPLAY",
    "HOME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "LC_MESSAGES",
    "MANGOHUD_CONFIG",
    "PATH",
    "PULSE_SERVER",
    "TERM",
    "TZ",
    "USER",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "XDG_CONFIG_HOME",
    "XDG_RUNTIME_DIR",
    "XMODIFIERS",
    "XCURSOR_SIZE",
];

/// The variable that marks every process of one launch (`liveness::scan`).
pub const TOKEN_VAR: &str = "PIRITA_RUN";

/// An environment in insertion order; a name appears once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Env(Vec<(String, String)>);

impl Env {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Sets `name`, replacing a value already there.
    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.0.iter_mut().find(|(key, _)| key == name) {
            Some(slot) => slot.1 = value,
            None => self.0.push((name.to_owned(), value)),
        }
    }

    /// Sets `name` only when nothing set it yet: the rules of a setting never
    /// override the person's own variables.
    pub fn or_set(&mut self, name: &str, value: impl Into<String>) {
        if self.get(name).is_none() {
            self.0.push((name.to_owned(), value.into()));
        }
    }

    /// Appends `value` to a list variable (`sep`-separated), creating it.
    pub fn append(&mut self, name: &str, value: &str, sep: &str) {
        match self.0.iter_mut().find(|(key, _)| key == name) {
            Some(slot) if !slot.1.is_empty() => {
                slot.1.push_str(sep);
                slot.1.push_str(value);
            }
            Some(slot) => slot.1 = value.to_owned(),
            None => self.0.push((name.to_owned(), value.to_owned())),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.0.retain(|(key, _)| key != name);
    }

    pub fn into_vec(self) -> Vec<(String, String)> {
        self.0
    }
}

/// The environment every Wine child of `prefix` starts from (a launch, a
/// new prefix, winetricks): the inherited host variables, the prefix, the
/// runner and its libraries. `lib_dirs` are the runner's library folders
/// that exist (`RunnerLayout::lib_dirs`).
pub fn prefix_env(host_env: &[(String, String)], runner: &RunnerLayout, prefix: &Path) -> Env {
    let mut env = Env::default();
    for (name, value) in host_env {
        if INHERITED.contains(&name.as_str()) {
            env.set(name, value.clone());
        }
    }
    env.set("WINEPREFIX", path_text(prefix));
    env.set("WINEARCH", "win64");
    env.set("WINE", path_text(&runner.wine));
    env.set("WINEDEBUG", "fixme-all");
    for dir in &runner.lib_dirs {
        env.append("LD_LIBRARY_PATH", &path_text(dir), ":");
    }
    env
}

pub(crate) fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
