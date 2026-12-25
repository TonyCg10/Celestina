//! Where Pirita keeps its bottles, runners, components and play sessions
//! (the design's Storage table).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use pirita_core::catalogue::Roots;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dirs {
    pub bottles: PathBuf,
    pub loose: PathBuf,
    pub runners: PathBuf,
    pub components: PathBuf,
    pub tools: PathBuf,
    pub art: PathBuf,
    pub copies: PathBuf,
    pub sessions: PathBuf,
    /// The person's own release sources (`~/.config/pirita/catalogue.toml`).
    pub catalogue: PathBuf,
    /// The person's SteamGridDB key (`~/.config/pirita/steamgriddb.toml`).
    pub steamgriddb: PathBuf,
}

impl Dirs {
    /// From `$XDG_DATA_HOME` and `$XDG_STATE_HOME`; `None` without a home.
    pub fn from_env() -> Option<Self> {
        Some(
            Self::under(
                &celestina_core::xdg::data_home()?,
                &celestina_core::xdg::state_home()?,
            )
            .with_config_home(&celestina_core::xdg::config_home()?),
        )
    }

    pub fn under(data_home: &Path, state_home: &Path) -> Self {
        let data = data_home.join("pirita");
        Self {
            bottles: data.join("botellas"),
            loose: data.join("sueltos"),
            runners: data.join("runners"),
            components: data.join("components"),
            tools: data.join("tools"),
            art: data.join("art"),
            copies: data.join("copias"),
            sessions: state_home.join("pirita").join("sessions.tsv"),
            // Tests keep it beside the data; `from_env` moves it to the config folder.
            catalogue: data.join("catalogue.toml"),
            steamgriddb: data.join("steamgriddb.toml"),
        }
    }

    /// Pirita's data folder, the one that holds every other here.
    pub fn data(&self) -> PathBuf {
        self.bottles
            .parent()
            .map_or_else(|| self.bottles.clone(), Path::to_path_buf)
    }

    /// Keeps the user's catalogue under `config_home`.
    pub fn with_config_home(mut self, config_home: &Path) -> Self {
        self.catalogue = config_home.join("pirita").join("catalogue.toml");
        self.steamgriddb = config_home.join("pirita").join("steamgriddb.toml");
        self
    }

    /// Where runners are looked for: Pirita's own, Steam's compatibility
    /// tools (native, Flatpak, system) and `wine` on `path`.
    pub fn roots(&self, home: &Path, path: &OsStr) -> Roots {
        Roots {
            pirita_runners: self.runners.clone(),
            steam_dirs: vec![
                home.join(".local/share/Steam/compatibilitytools.d"),
                home.join(
                    ".var/app/com.valvesoftware.Steam/.local/share/Steam/compatibilitytools.d",
                ),
                PathBuf::from("/usr/share/steam/compatibilitytools.d"),
            ],
            path_dirs: std::env::split_paths(path)
                .filter(|dir| dir.is_absolute())
                .collect(),
        }
    }
}
