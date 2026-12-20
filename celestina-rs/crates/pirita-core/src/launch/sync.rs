//! What a Proton tree run as plain Wine needs in the prefix before each run,
//! as Bottles does: its `libvkd3d` DLLs from the tree's default prefix, its
//! fonts and its ICU DLLs linked in.

use std::path::{Path, PathBuf};

/// One preparation of the prefix from the runner's tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileSync {
    /// Copy, skipped when the destination has the same size and time.
    Copy { from: PathBuf, to: PathBuf },
    /// Link every file of `from_dir` whose extension is one of `exts` into
    /// `to_dir`, replacing nothing that is not already a link.
    LinkAll {
        from_dir: PathBuf,
        exts: &'static [&'static str],
        to_dir: PathBuf,
    },
}

const VKD3D_LIBS: &[&str] = &[
    "libvkd3d-1.dll",
    "libvkd3d-shader-1.dll",
    "libvkd3d-utils-1.dll",
];

/// The preparation a Proton tree at `dist` needs in `prefix`.
pub fn proton_sync(dist: &Path, prefix: &Path) -> Vec<FileSync> {
    let windows = prefix.join("drive_c/windows");
    let default_pfx = dist.join("share/default_pfx/drive_c/windows");
    let mut steps = Vec::new();
    for dir in ["system32", "syswow64"] {
        for lib in VKD3D_LIBS {
            steps.push(FileSync::Copy {
                from: default_pfx.join(dir).join(lib),
                to: windows.join(dir).join(lib),
            });
        }
    }
    for fonts in ["share/fonts", "share/wine/fonts"] {
        steps.push(FileSync::LinkAll {
            from_dir: dist.join(fonts),
            exts: &["ttf", "ttc"],
            to_dir: windows.join("Fonts"),
        });
    }
    for (arch, dir) in [("x86_64-windows", "system32"), ("i386-windows", "syswow64")] {
        steps.push(FileSync::LinkAll {
            from_dir: dist.join("lib/wine/icu").join(arch),
            exts: &["dll"],
            to_dir: windows.join(dir),
        });
    }
    steps
}
