//! The real machine's side of the leftover lists: installed packages and Flatpak apps with
//! their desktop entries.

use std::{io::Read, path::PathBuf, time::Duration};

use malaquita_core::{
    alpm_read::{AlpmDb, PackageApps, PackageDb},
    flatpak::parse_list,
    leftovers::{parse_desktop, App, DesktopEntry},
};

use crate::exec;

use super::Software;

/// Largest desktop entry read.
const DESKTOP_BYTES: u64 = 64 * 1024;

/// The first bytes of a file: the `[Desktop Entry]` group opens it, however long it is.
fn read_head(path: &std::path::Path, max: u64) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(max)
        .read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn entry(path: &std::path::Path) -> Option<DesktopEntry> {
    let id = path.file_stem()?.to_str()?;
    let text = read_head(path, DESKTOP_BYTES).ok()?;
    Some(parse_desktop(id, &text))
}

fn packages() -> Option<Vec<App>> {
    let db = AlpmDb::open().ok()?;
    read(db.package_apps())
}

/// A system has packages: an empty local database was not read.
fn read(packages: Vec<PackageApps>) -> Option<Vec<App>> {
    if packages.is_empty() {
        return None;
    }
    Some(
        packages
            .into_iter()
            .map(|package| {
                let desktops: Vec<DesktopEntry> = package
                    .desktops
                    .iter()
                    .filter_map(|path| entry(&PathBuf::from("/").join(path)))
                    .collect();
                let mut app = App::package(&package.name, &package.base);
                if let Some(name) = desktops.iter().find_map(|d| d.name.clone()) {
                    app.display = name;
                }
                app.desktops = desktops;
                app.aliases = package.aliases;
                app
            })
            .collect(),
    )
}

fn flatpaks() -> Option<Vec<App>> {
    flatpaks_of(exec::which("flatpak"))
}

/// No `flatpak` is no Flatpak app; one that does not answer well says nothing.
fn flatpaks_of(program: Option<PathBuf>) -> Option<Vec<App>> {
    let Some(flatpak) = program else {
        return Some(Vec::new());
    };
    let got = exec::capture(
        &flatpak,
        &[
            "list",
            "--app",
            "--columns=application,name,version,origin,installation",
        ],
        Duration::from_secs(20),
        1 << 20,
    )
    .ok()
    .filter(|got| got.exit == Some(0))?;
    let user = celestina_core::xdg::data_home().map(|d| d.join("flatpak/exports/share"));
    let exports: Vec<PathBuf> = [Some(PathBuf::from("/var/lib/flatpak/exports/share")), user]
        .into_iter()
        .flatten()
        .collect();
    Some(
        parse_list(&got.stdout)
            .into_iter()
            .map(|row| {
                let name = if row.name.is_empty() {
                    &row.id
                } else {
                    &row.name
                };
                let mut app = App::flatpak(&row.id, name);
                app.desktops = exports
                    .iter()
                    .filter_map(|dir| entry(&dir.join(format!("applications/{}.desktop", row.id))))
                    .take(1)
                    .collect();
                app
            })
            .collect(),
    )
}

/// Reads the real machine; blocks.
pub fn software() -> Software {
    let packages = packages();
    let flatpaks = flatpaks();
    Software {
        packages_known: packages.is_some(),
        flatpaks_known: flatpaks.is_some(),
        apps: packages.into_iter().chain(flatpaks).flatten().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_list_is_not_an_empty_one() {
        assert_eq!(flatpaks_of(exec::which("false")), None);
        assert_eq!(flatpaks_of(None), Some(Vec::new()));
        assert_eq!(read(Vec::new()), None);
    }

    #[test]
    fn a_long_desktop_entry_is_read_from_its_head() {
        let path = std::env::temp_dir().join(format!(
            "malaquita-long-entry-{}.desktop",
            std::process::id()
        ));
        let text = format!(
            "[Desktop Entry]\nName=Long\n{}",
            "Comment[x]=y\n".repeat(8000)
        );
        std::fs::write(&path, text).expect("written");
        let read = entry(&path);
        std::fs::remove_file(&path).expect("removed");
        assert_eq!(read.and_then(|e| e.name).as_deref(), Some("Long"));
    }
}
