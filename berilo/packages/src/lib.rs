//! Script packages at run time (threat model 6.2): the house packages built
//! into the binary, which pages each runs on, and the code and style a frame
//! gets when its bridge is ready.

pub mod store;

use std::collections::BTreeMap;

use berilo_core::package::{Origin, Package, PackageError, RunAt};
use url::Url;

/// House packages: (manifest, [(file, text)]). Built in, so nothing on disk
/// can change what runs on every site.
const HOUSE: &[(&str, &[(&str, &str)])] = &[(
    include_str!("../../paquetes/ampliador/manifest.toml"),
    &[(
        "ampliador.js",
        include_str!("../../paquetes/ampliador/ampliador.js"),
    )],
)];

/// A package ready to run: its code and style as checked.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub package: Package,
    scripts: Vec<(String, String)>,
    css: String,
}

impl Loaded {
    /// From a manifest and the text of its files; a listed file missing
    /// refuses the package.
    pub fn new(
        manifest: &str,
        origin: Origin,
        files: &[(&str, &str)],
    ) -> Result<Self, PackageError> {
        let package = Package::from_manifest(manifest, origin)?;
        let files = files
            .iter()
            .map(|(n, t)| ((*n).to_owned(), t.as_bytes().to_vec()))
            .collect();
        Self::from_files(package, &files)
    }

    /// From a checked folder's files (as read once by `load_folder`); a
    /// file that is not UTF-8 refuses the package.
    pub fn from_files(
        package: Package,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Self, PackageError> {
        let text = |name: &String| {
            files
                .get(name)
                .and_then(|b| std::str::from_utf8(b).ok())
                .map(str::to_owned)
                .ok_or_else(|| PackageError::BadPath(name.clone()))
        };
        let scripts = package
            .manifest
            .scripts
            .iter()
            .map(|name| text(name).map(|t| (name.clone(), t)))
            .collect::<Result<Vec<_>, _>>()?;
        let css = package
            .manifest
            .styles
            .iter()
            .map(text)
            .collect::<Result<Vec<_>, _>>()?
            .join("\n");
        Ok(Self {
            package,
            scripts,
            css,
        })
    }

    /// Each script wrapped for `ExecuteJavaScript`: its own scope, run when
    /// the manifest says.
    fn wrapped(&self) -> impl Iterator<Item = String> + '_ {
        let start = self.package.manifest.run_at == RunAt::DocumentStart;
        self.scripts.iter().map(move |(_, code)| {
            let body = format!("(function () {{\n{code}\n}})");
            if start {
                format!("{body}();")
            } else {
                format!(
                    "(() => {{ const run = {body}; if (document.readyState === \"loading\") \
                     document.addEventListener(\"DOMContentLoaded\", run, {{ once: true }}); else run(); }})();"
                )
            }
        })
    }
}

/// The packages of a window's profile.
#[derive(Clone, Debug, Default)]
pub struct Packages {
    loaded: Vec<Loaded>,
}

/// What a frame gets: style sheets joined, and scripts with the package id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForFrame {
    pub css: String,
    pub scripts: Vec<(String, String)>,
}

impl Packages {
    /// The house packages; a broken one is left out and named.
    pub fn house() -> (Self, Vec<(String, PackageError)>) {
        let mut loaded = Vec::new();
        let mut broken = Vec::new();
        for (manifest, files) in HOUSE {
            match Loaded::new(manifest, Origin::House, files) {
                Ok(package) => loaded.push(package),
                Err(error) => broken.push((
                    manifest.lines().next().unwrap_or_default().to_owned(),
                    error,
                )),
            }
        }
        (Self { loaded }, broken)
    }

    pub fn with(loaded: Vec<Loaded>) -> Self {
        Self { loaded }
    }

    pub fn loaded(&self) -> &[Loaded] {
        &self.loaded
    }

    /// The house packages and a profile's own.
    pub fn house_and(user: Vec<Loaded>) -> Self {
        let (mut packages, _) = Self::house();
        packages.loaded.extend(user);
        packages
    }

    /// What runs in a frame at `url`. Never on `file:`, the vault's sites or
    /// a DevTools view (whose frames never report ready).
    pub fn for_frame(&self, url: &str) -> ForFrame {
        let Ok(url) = Url::parse(url) else {
            return ForFrame::default();
        };
        let mut out = ForFrame::default();
        for loaded in self.loaded.iter().filter(|l| l.package.runs_on(&url)) {
            if !loaded.css.is_empty() {
                out.css.push_str(&loaded.css);
                out.css.push('\n');
            }
            out.scripts.extend(
                loaded
                    .wrapped()
                    .map(|code| (loaded.package.manifest.id.clone(), code)),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn house_packages_load() {
        let (house, broken) = Packages::house();
        assert!(broken.is_empty(), "{broken:?}");
        let frame = house.for_frame("https://news.example.org/");
        assert_eq!(frame.scripts.len(), 1);
        assert_eq!(frame.scripts[0].0, "ampliador");
        assert!(
            frame.scripts[0].1.contains("DOMContentLoaded"),
            "run at document end"
        );
    }

    #[test]
    fn package_never_runs_on_vault_site_or_file() {
        let (house, _) = Packages::house();
        for url in [
            "https://vault.bitwarden.com/",
            "https://bitwarden.eu/x",
            "file:///home/x.html",
            "not a url",
        ] {
            assert_eq!(house.for_frame(url), ForFrame::default(), "{url}");
        }
    }

    #[test]
    fn user_package_runs_only_on_its_sites() {
        let manifest = "id = \"lectura\"\nname = \"L\"\nversion = \"1\"\nauthor = \"a\"\n\
                        sites = [\"https://elpais.com/*\"]\nstyles = [\"a.css\"]\n";
        let loaded = Loaded::new(manifest, Origin::User, &[("a.css", "p { color: red }")]);
        let packages = Packages::with(loaded.into_iter().collect());
        assert!(packages
            .for_frame("https://elpais.com/x")
            .css
            .contains("color: red"));
        assert_eq!(
            packages.for_frame("https://eldiario.es/"),
            ForFrame::default()
        );
    }

    #[test]
    fn missing_file_refuses_the_package() {
        let manifest = "id = \"x\"\nname = \"X\"\nversion = \"1\"\nauthor = \"a\"\n\
                        sites = [\"https://a.example/*\"]\nscripts = [\"m.js\"]\n";
        assert!(Loaded::new(manifest, Origin::User, &[]).is_err());
    }
}
