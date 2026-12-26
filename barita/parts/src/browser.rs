//! Whether an application is a web browser (its desktop entry's `Categories`), for the warning
//! about encrypted DNS. Reads files: a worker's, never the loop's.

use std::path::PathBuf;

use celestina_core::desktop_entry::{application_search_dirs, find};

/// The preview's browsers, what the fake source's applications answer.
const PREVIEW_BROWSERS: [&str; 1] = ["flatpak:one.ablaze.floorp"];
const SYSTEM_FLATPAK: &str = "/var/lib/flatpak/exports/share/applications";

pub fn preview_is_browser(key: &str) -> bool {
    PREVIEW_BROWSERS.contains(&key)
}

/// The XDG application directories and Flatpak's exports, which a session may leave out of
/// `XDG_DATA_DIRS`.
pub fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = application_search_dirs();
    let user = celestina_core::xdg::data_home()
        .map(|home| home.join("flatpak/exports/share/applications"));
    for dir in user.into_iter().chain([PathBuf::from(SYSTEM_FLATPAK)]) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Whether the desktop entry behind a `desktop:` or `flatpak:` key in `dirs` says `WebBrowser`.
/// Any other key, or no readable entry, is not one.
pub fn is_browser_in(dirs: &[PathBuf], key: &str) -> bool {
    let Some(id) = key
        .strip_prefix("desktop:")
        .or_else(|| key.strip_prefix("flatpak:"))
    else {
        return false;
    };
    find(dirs, &format!("{id}.desktop"))
        .is_some_and(|entry| entry.categories.iter().any(|c| c == "WebBrowser"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_entry_that_says_web_browser_is_one() {
        let dir = std::env::temp_dir().join(format!("barita-browser-{}", std::process::id()));
        let made = std::fs::create_dir_all(&dir).and_then(|()| {
            std::fs::write(
                dir.join("one.example.Web.desktop"),
                "[Desktop Entry]\nType=Application\nName=Web\nCategories=Network;WebBrowser;\n",
            )
        });
        assert!(made.is_ok());
        let dirs = [dir.clone()];
        assert!(is_browser_in(&dirs, "flatpak:one.example.Web"));
        assert!(is_browser_in(&dirs, "desktop:one.example.Web"));
        assert!(!is_browser_in(&dirs, "user:one.example.Web"));
        assert!(!is_browser_in(&dirs, "desktop:one.example.Other"));
        assert!(std::fs::remove_dir_all(&dir).is_ok());
    }
}
