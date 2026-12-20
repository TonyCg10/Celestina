//! The component DLLs a prefix needs (DXVK, VKD3D-Proton, dxvk-nvapi,
//! LatencyFleX), where each is copied from and to, and the `WINEDLLOVERRIDES`
//! entries a program's own choice adds over its bottle's.

use std::path::{Path, PathBuf};

/// The DLLs DXVK replaces.
pub const DXVK_DLLS: &[&str] = &["d3d8", "d3d9", "d3d10core", "d3d11", "dxgi"];
/// The DLLs VKD3D-Proton replaces.
pub const VKD3D_DLLS: &[&str] = &["d3d12", "d3d12core"];
/// dxvk-nvapi's 64-bit and 32-bit DLLs.
pub const NVAPI_DLLS: &[&str] = &["nvapi64", "nvapi"];
/// LatencyFleX's Wine-side DLLs.
pub const LFX_DLLS: &[&str] = &["latencyflex_layer", "latencyflex_wine"];

/// One DLL copied into the prefix; the file it replaces is kept once as
/// `backup` (`<dll>.bck`), as Bottles does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DllInstall {
    pub from: PathBuf,
    pub to: PathBuf,
    pub backup: PathBuf,
}

/// The component kinds a prefix takes DLLs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    Dxvk,
    Vkd3d,
    Nvapi,
    LatencyFlex,
}

impl Component {
    pub fn dlls(self) -> &'static [&'static str] {
        match self {
            Component::Dxvk => DXVK_DLLS,
            Component::Vkd3d => VKD3D_DLLS,
            Component::Nvapi => NVAPI_DLLS,
            Component::LatencyFlex => LFX_DLLS,
        }
    }
}

fn install(from: PathBuf, prefix: &Path, windows_dir: &str, dll: &str) -> DllInstall {
    let to = prefix
        .join("drive_c/windows")
        .join(windows_dir)
        .join(format!("{dll}.dll"));
    let backup = to.with_extension("dll.bck");
    DllInstall { from, to, backup }
}

/// The copies `component` from its folder `dir` needs in `prefix`: 64-bit
/// DLLs into `system32`, 32-bit ones into `syswow64`.
pub fn installs(component: Component, dir: &Path, prefix: &Path) -> Vec<DllInstall> {
    match component {
        Component::Dxvk | Component::Vkd3d => {
            let x32 = if component == Component::Dxvk {
                "x32"
            } else {
                "x86"
            };
            component
                .dlls()
                .iter()
                .flat_map(|dll| {
                    [
                        install(
                            dir.join("x64").join(format!("{dll}.dll")),
                            prefix,
                            "system32",
                            dll,
                        ),
                        install(
                            dir.join(x32).join(format!("{dll}.dll")),
                            prefix,
                            "syswow64",
                            dll,
                        ),
                    ]
                })
                .collect()
        }
        Component::Nvapi => vec![
            install(dir.join("x64/nvapi64.dll"), prefix, "system32", "nvapi64"),
            install(dir.join("x32/nvapi.dll"), prefix, "syswow64", "nvapi"),
        ],
        Component::LatencyFlex => LFX_DLLS
            .iter()
            .map(|dll| {
                install(
                    dir.join("wine/usr/lib/wine/x86_64-windows")
                        .join(format!("{dll}.dll")),
                    prefix,
                    "system32",
                    dll,
                )
            })
            .collect(),
    }
}

/// `a,b,c=value`: one `WINEDLLOVERRIDES` entry for several DLLs.
pub(crate) fn override_entry(dlls: &[&str], value: &str) -> String {
    format!("{}={value}", dlls.join(","))
}
