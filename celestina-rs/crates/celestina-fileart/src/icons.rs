//! Icon themes: an `Icon=` value to a file on disk (configured theme,
//! `hicolor`, `pixmaps`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Where icons are looked for.
pub(crate) struct Dirs {
    /// `icons` folders, the user's first.
    pub roots: Vec<PathBuf>,
    pub pixmaps: PathBuf,
    /// Themes in the order searched.
    pub themes: Vec<String>,
}

impl Dirs {
    /// This session's folders and themes.
    pub(crate) fn user() -> Dirs {
        let mut roots = Vec::new();
        if let Some(data_home) = celestina_core::xdg::data_home() {
            roots.push(data_home.join("icons"));
        }
        roots.push(PathBuf::from("/usr/local/share/icons"));
        roots.push(PathBuf::from("/usr/share/icons"));
        static THEMES: OnceLock<Vec<String>> = OnceLock::new();
        let themes = THEMES
            .get_or_init(|| themes(&roots, configured_theme()))
            .clone();
        Dirs {
            roots,
            pixmaps: PathBuf::from("/usr/share/pixmaps"),
            themes,
        }
    }

    /// The file `icon` names, among the extensions given in order of
    /// preference: an absolute path as it is, else the themes' largest, else
    /// `pixmaps`.
    pub(crate) fn find(&self, icon: &str, extensions: &[&str]) -> Option<PathBuf> {
        let direct = Path::new(icon);
        if direct.is_absolute() {
            return direct.is_file().then(|| direct.to_path_buf());
        }
        // A name, never a route out of the icon folders.
        if icon.is_empty() || icon.contains('/') {
            return None;
        }
        for root in &self.roots {
            for theme in &self.themes {
                for size in [
                    "scalable",
                    "1024x1024",
                    "512x512",
                    "256x256",
                    "192x192",
                    "128x128",
                    "96x96",
                    "64x64",
                    "48x48",
                    "32x32",
                ] {
                    for extension in extensions {
                        let candidate = root
                            .join(theme)
                            .join(size)
                            .join("apps")
                            .join(format!("{icon}.{extension}"));
                        if candidate.is_file() {
                            return Some(candidate);
                        }
                    }
                }
            }
        }
        // The flat folder older than the theme specification, still used by
        // installers.
        extensions
            .iter()
            .map(|extension| self.pixmaps.join(format!("{icon}.{extension}")))
            .find(|candidate| candidate.is_file())
    }
}

/// The configured theme with what it inherits, then the fallbacks; `hicolor`
/// is the one the icon theme specification requires.
fn themes(roots: &[PathBuf], configured: Option<String>) -> Vec<String> {
    let mut ordered = Vec::new();
    if let Some(configured) = configured {
        push_theme(&mut ordered, roots, configured, 0);
    }
    for fallback in ["Adwaita", "breeze", "hicolor"] {
        if !ordered.iter().any(|theme| theme == fallback) {
            ordered.push(fallback.to_owned());
        }
    }
    ordered
}

/// Adds `theme` and what its `index.theme` inherits. Bounded: `Inherits` is
/// written by hand and may point back at itself.
fn push_theme(ordered: &mut Vec<String>, roots: &[PathBuf], theme: String, depth: u8) {
    if depth > 4 || ordered.contains(&theme) {
        return;
    }
    ordered.push(theme.clone());
    for root in roots {
        let Ok(index) = std::fs::read_to_string(root.join(&theme).join("index.theme")) else {
            continue;
        };
        let inherits = index
            .lines()
            .find_map(|line| line.trim().strip_prefix("Inherits="));
        if let Some(inherits) = inherits {
            for parent in inherits.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                push_theme(ordered, roots, parent.to_owned(), depth + 1);
            }
            return;
        }
    }
}

/// The icon theme as GTK and KDE record it in the session's settings files.
fn configured_theme() -> Option<String> {
    let config = celestina_core::xdg::config_home()?;
    for (file, key) in [
        ("gtk-4.0/settings.ini", "gtk-icon-theme-name"),
        ("gtk-3.0/settings.ini", "gtk-icon-theme-name"),
        ("kdeglobals", "Icon"),
    ] {
        let Ok(text) = std::fs::read_to_string(config.join(file)) else {
            continue;
        };
        let found = text.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim().to_owned())
        });
        if let Some(theme) = found.filter(|theme| !theme.is_empty()) {
            return Some(theme);
        }
    }
    None
}

/// The icon file (SVG, PNG or XPM) an `Icon=` value names, for callers that
/// draw it themselves. Blocking. Names are remembered, misses included: one
/// search costs on the order of a hundred `stat` calls.
#[must_use]
pub fn resolve_icon(icon: &str) -> Option<PathBuf> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<PathBuf>>>> = OnceLock::new();
    if Path::new(icon).is_absolute() {
        return Path::new(icon).is_file().then(|| PathBuf::from(icon));
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(known) = cache.lock().ok().and_then(|cache| cache.get(icon).cloned()) {
        return known;
    }
    let found = Dirs::user().find(icon, &["svg", "png", "xpm"]);
    if let Ok(mut cache) = cache.lock() {
        cache.insert(icon.to_owned(), found.clone());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{resolve_icon, themes};

    #[test]
    fn the_vector_of_a_theme_wins_over_its_rasters() {
        let root = std::env::temp_dir().join(format!("fileart-icons-{}", std::process::id()));
        let dirs = super::Dirs {
            roots: vec![root.clone()],
            pixmaps: root.join("pixmaps"),
            themes: vec!["hicolor".to_owned()],
        };
        let png = root.join("hicolor/48x48/apps/x.png");
        let svg = root.join("hicolor/scalable/apps/x.svg");
        for file in [&png, &svg] {
            let made = file
                .parent()
                .map(std::fs::create_dir_all)
                .map(|_| std::fs::write(file, b"x"));
            assert!(matches!(made, Some(Ok(()))));
        }
        assert_eq!(dirs.find("x", &["svg", "png"]), Some(svg));
        assert_eq!(dirs.find("x", &["png"]), Some(png));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hicolor_is_always_searched() {
        for configured in [None, Some("Nope".to_owned()), Some("hicolor".to_owned())] {
            let order = themes(&[], configured);
            assert_eq!(order.iter().filter(|theme| *theme == "hicolor").count(), 1);
        }
    }

    #[test]
    fn a_missing_icon_stays_missing() {
        let name = format!("no-such-icon-{}", std::process::id());
        assert_eq!(resolve_icon(&name), None);
        assert_eq!(resolve_icon(&name), None);
        assert_eq!(resolve_icon("/no/such/icon.png"), None);
    }
}
