//! Installed packages of a profile: `paquetes.toml` (ids, pinned hashes,
//! development folders) and the unpacked folders under `paquetes/`.
//! Install, update and removal; everything here blocks, so workers call it.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use berilo_core::package::{self, Additions, Origin, Package, PackageError, MAX_PACKAGE_BYTES};
use serde::{Deserialize, Serialize};

use super::Loaded;

const STATE: &str = "paquetes.toml";
const FOLDER: &str = "paquetes";
const STATE_MAX_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    #[serde(default)]
    package: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    /// A development folder, loaded in place and not pinned. Before
    /// `hashes`: TOML writes plain values before tables.
    #[serde(default)]
    folder: Option<PathBuf>,
    /// The pinned SHA-256 of each file; empty for a development folder.
    #[serde(default)]
    hashes: BTreeMap<String, String>,
}

/// A package checked and waiting for the person's answer on the sheet.
#[derive(Debug)]
pub struct Pending {
    pub package: Package,
    /// What it adds over the installed version, when it is an update.
    pub update: Option<Additions>,
    staged: Staged,
}

#[derive(Debug)]
enum Staged {
    /// Unpacked under the profile's folder, waiting to be renamed in.
    Unpacked {
        dir: PathBuf,
        hashes: BTreeMap<String, String>,
    },
    Development(PathBuf),
}

/// Why a profile's package did not load.
#[derive(Debug, PartialEq, Eq)]
pub struct Broken {
    pub id: String,
    pub error: PackageError,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// The store of the profile folder `perfiles/<id>`.
    pub fn new(profile_dir: PathBuf) -> Self {
        Self { dir: profile_dir }
    }

    fn state(&self) -> State {
        let path = self.dir.join(STATE);
        let small = fs::metadata(&path).is_ok_and(|m| m.len() <= STATE_MAX_BYTES);
        small
            .then(|| fs::read_to_string(&path).ok())
            .flatten()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn save(&self, state: &State) -> io::Result<()> {
        let text = toml::to_string(state).map_err(io::Error::other)?;
        berilo_core::store::write_private(&self.dir.join(STATE), text.as_bytes())
    }

    fn folder(&self, id: &str) -> PathBuf {
        self.dir.join(FOLDER).join(id)
    }

    /// Every installed package, checked again: a file that no longer
    /// matches its pinned hash leaves the package out, named in `Broken`.
    pub fn load(&self) -> (Vec<Loaded>, Vec<Broken>) {
        let mut loaded = Vec::new();
        let mut broken = Vec::new();
        for entry in self.state().package {
            let result = match &entry.folder {
                Some(folder) => package::load_folder(folder, Origin::Development, None),
                None => {
                    package::load_folder(&self.folder(&entry.id), Origin::User, Some(&entry.hashes))
                }
            }
            .and_then(|(package, files)| {
                if package.manifest.id != entry.id {
                    return Err(PackageError::Tampered(package::MANIFEST.to_owned()));
                }
                Loaded::from_files(package, &files)
            });
            match result {
                Ok(package) => loaded.push(package),
                Err(error) => broken.push(Broken {
                    id: entry.id,
                    error,
                }),
            }
        }
        (loaded, broken)
    }

    /// A package archive the person picked: read (capped), unpacked into a
    /// staging folder and checked. Nothing is installed until [`Self::install`].
    pub fn stage_archive(&self, archive: &Path) -> Result<Pending, PackageError> {
        let bytes = read_capped(archive)?;
        let staging =
            self.dir
                .join(FOLDER)
                .join(format!(".nuevo-{}-{}", std::process::id(), next()));
        fs::create_dir_all(self.dir.join(FOLDER)).map_err(io_error)?;
        let checked = package::unpack(&bytes, &staging)
            .and_then(|()| package::check_folder(&staging, Origin::User));
        match checked {
            Ok((package, hashes)) => Ok(self.pending(
                package,
                Staged::Unpacked {
                    dir: staging,
                    hashes,
                },
            )),
            Err(error) => {
                let _ = fs::remove_dir_all(&staging);
                Err(error)
            }
        }
    }

    /// A development folder, loaded where it is (6.2: not pinned).
    pub fn stage_folder(&self, folder: &Path) -> Result<Pending, PackageError> {
        let (package, _) = package::check_folder(folder, Origin::Development)?;
        Ok(self.pending(package, Staged::Development(folder.to_path_buf())))
    }

    fn pending(&self, package: Package, staged: Staged) -> Pending {
        let installed = self
            .state()
            .package
            .into_iter()
            .find(|e| e.id == package.manifest.id);
        let update = installed.and_then(|entry| {
            let old = match &entry.folder {
                Some(folder) => package::check_folder(folder, Origin::Development),
                None => package::check_folder(&self.folder(&entry.id), Origin::User),
            };
            old.ok()
                .map(|(old, _)| package::update_additions(&old, &package))
        });
        Pending {
            package,
            update,
            staged,
        }
    }

    /// The person said yes: the staged files replace any older version and
    /// the hashes are pinned.
    pub fn install(&self, pending: Pending) -> io::Result<()> {
        let id = pending.package.manifest.id.clone();
        let mut state = self.state();
        state.package.retain(|e| e.id != id);
        let target = self.folder(&id);
        match pending.staged {
            Staged::Unpacked { dir, hashes } => {
                let old =
                    self.dir
                        .join(FOLDER)
                        .join(format!(".viejo-{}-{}", std::process::id(), next()));
                let had_old = fs::rename(&target, &old).is_ok();
                if let Err(e) = fs::rename(&dir, &target) {
                    if had_old {
                        let _ = fs::rename(&old, &target);
                    }
                    let _ = fs::remove_dir_all(&dir);
                    return Err(e);
                }
                if had_old {
                    let _ = fs::remove_dir_all(&old);
                }
                state.package.push(Entry {
                    id,
                    folder: None,
                    hashes,
                });
            }
            Staged::Development(folder) => {
                let _ = fs::remove_dir_all(&target);
                state.package.push(Entry {
                    id,
                    folder: Some(folder),
                    hashes: BTreeMap::new(),
                });
            }
        }
        self.save(&state)
    }

    /// The person said no: the staged files go.
    pub fn discard(&self, pending: Pending) {
        if let Staged::Unpacked { dir, .. } = pending.staged {
            let _ = fs::remove_dir_all(dir);
        }
    }

    /// Removes a package and its files (never a development folder's).
    pub fn remove(&self, id: &str) -> io::Result<()> {
        let mut state = self.state();
        let before = state.package.len();
        state.package.retain(|e| e.id != id);
        if state.package.len() == before {
            return Ok(());
        }
        self.save(&state)?;
        let target = self.folder(id);
        match fs::remove_dir_all(&target) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

fn next() -> u64 {
    static N: AtomicU64 = AtomicU64::new(0);
    N.fetch_add(1, Ordering::Relaxed)
}

fn io_error(e: io::Error) -> PackageError {
    PackageError::Io(e.to_string())
}

fn read_capped(path: &Path) -> Result<Vec<u8>, PackageError> {
    use std::io::Read;
    let file = fs::File::open(path).map_err(io_error)?;
    if !file.metadata().map_err(io_error)?.is_file() {
        return Err(PackageError::NotRegular(path.display().to_string()));
    }
    let mut bytes = Vec::new();
    file.take(MAX_PACKAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() as u64 > MAX_PACKAGE_BYTES {
        return Err(PackageError::TooLarge);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn temp(tag: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("berilo-store-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn folder(dir: &Path, sites: &str, code: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let src = dir.join("src");
        let _ = fs::remove_dir_all(&src);
        fs::create_dir_all(&src)?;
        fs::write(
            src.join(package::MANIFEST),
            format!("id = \"zoom\"\nname = \"Zoom\"\nversion = \"1\"\nauthor = \"a\"\nsites = [{sites}]\nscripts = [\"m.js\"]\n"),
        )
        ?;
        fs::write(src.join("m.js"), code)?;
        Ok(src)
    }

    fn zip_folder(src: &Path, out: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let mut zip = zip::ZipWriter::new(fs::File::create(out)?);
        for name in [package::MANIFEST, "m.js"] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(&fs::read(src.join(name))?)?;
        }
        zip.finish()?;
        Ok(())
    }

    #[test]
    fn install_pins_and_tampering_disables() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("pin")?;
        let store = Store::new(dir.join("perfil"));
        let src = folder(&dir, "\"https://a.example/*\"", "console.log(1)")?;
        zip_folder(&src, &dir.join("p.zip"))?;
        let pending = store.stage_archive(&dir.join("p.zip"))?;
        assert!(pending.update.is_none());
        store.install(pending)?;
        let (loaded, broken) = store.load();
        assert_eq!((loaded.len(), broken.len()), (1, 0));
        fs::write(
            dir.join("perfil/paquetes/zoom/m.js"),
            "fetch('https://evil.example')",
        )?;
        let (loaded, broken) = store.load();
        assert_eq!(loaded.len(), 0);
        assert_eq!(
            broken,
            vec![Broken {
                id: "zoom".into(),
                error: PackageError::Tampered("m.js".into())
            }]
        );
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn manifest_edit_on_disk_disables_the_package() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("pin-manifest")?;
        let store = Store::new(dir.join("perfil"));
        let src = folder(&dir, "\"https://a.example/*\"", "console.log(1)")?;
        zip_folder(&src, &dir.join("p.zip"))?;
        let pending = store.stage_archive(&dir.join("p.zip"))?;
        store.install(pending)?;
        let installed = dir.join("perfil/paquetes/zoom").join(package::MANIFEST);
        let text = fs::read_to_string(&installed)?;
        fs::write(&installed, text.replace("a.example", "bank.example"))?;
        let (loaded, broken) = store.load();
        assert_eq!(loaded.len(), 0);
        assert_eq!(
            broken,
            vec![Broken {
                id: "zoom".into(),
                error: PackageError::Tampered(package::MANIFEST.into())
            }]
        );
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn update_shows_new_sites_and_discard_leaves_nothing() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = temp("update")?;
        let store = Store::new(dir.join("perfil"));
        let src = folder(&dir, "\"https://a.example/*\"", "1")?;
        zip_folder(&src, &dir.join("p.zip"))?;
        store.install(store.stage_archive(&dir.join("p.zip"))?)?;
        let src = folder(
            &dir,
            "\"https://a.example/*\", \"https://b.example/*\"",
            "2",
        )?;
        zip_folder(&src, &dir.join("p2.zip"))?;
        let pending = store.stage_archive(&dir.join("p2.zip"))?;
        assert!(
            pending.update.as_ref().is_some_and(|a| !a.is_empty()),
            "new host must be asked"
        );
        store.discard(pending);
        let left: Vec<_> = fs::read_dir(dir.join("perfil/paquetes"))?
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from("zoom")]);
        assert_eq!(
            fs::read_to_string(dir.join("perfil/paquetes/zoom/m.js"))?,
            "1"
        );
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn remove_deletes_files_but_not_a_development_folder() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = temp("remove")?;
        let store = Store::new(dir.join("perfil"));
        let src = folder(&dir, "\"https://a.example/*\"", "1")?;
        store.install(store.stage_folder(&src)?)?;
        assert_eq!(store.load().0.len(), 1);
        store.remove("zoom")?;
        assert!(src.join("m.js").exists());
        assert_eq!(store.load().0.len(), 0);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn bad_archive_leaves_no_staging() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("bad")?;
        let store = Store::new(dir.join("perfil"));
        fs::write(dir.join("x.zip"), b"not a zip")?;
        assert!(store.stage_archive(&dir.join("x.zip")).is_err());
        assert_eq!(fs::read_dir(dir.join("perfil/paquetes"))?.count(), 0);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
