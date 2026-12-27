//! Components page: DXVK, VKD3D-Proton, dxvk-nvapi, LatencyFlex and
//! winetricks, installed and available, in the shape of the runners page.

use std::fs;

use celestina_app::{
    controls::{icon_button, Label},
    ViewCx,
};
use celestina_ui::{Key, View};
use pirita_core::catalogue::Kind;

use super::runners::{available_rows, delete_component_key, sources_plate, Available, Catalog};
use crate::copy;
use pirita_io::paths::Dirs;
use pirita_io::runners::{install_dir, kind_dir, Installed, SOURCE_FILE};

const KINDS: [Kind; 4] = [Kind::Dxvk, Kind::Vkd3d, Kind::Nvapi, Kind::LatencyFlex];

/// The components under `components/<kind>/` and winetricks' files in `tools/`. Blocking.
pub fn read(dirs: &Dirs) -> Vec<Installed> {
    let mut out = Vec::new();
    for kind in KINDS {
        let Some(name) = kind_dir(kind) else { continue };
        let Ok(read) = fs::read_dir(dirs.components.join(name)) else {
            continue;
        };
        let mut found: Vec<Installed> = read
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter(|e| !e.file_name().to_string_lossy().ends_with(".staging"))
            .map(|e| Installed {
                kind,
                tag: e.file_name().to_string_lossy().into_owned(),
                origin: fs::read_to_string(e.path().join(SOURCE_FILE))
                    .map(|t| t.trim().to_owned())
                    .unwrap_or_default(),
            })
            .collect();
        found.sort_by(|a, b| b.tag.cmp(&a.tag));
        out.extend(found);
    }
    if let Some((_, tag)) = super::winetricks_script(&dirs.tools) {
        out.push(Installed {
            kind: Kind::Winetricks,
            tag,
            origin: "Pirita".to_owned(),
        });
    }
    out
}

/// Deletes one installed component; winetricks' file or a component folder.
///
/// # Errors
///
/// The component is in use (`uses` > 0), or the text of the failure.
pub fn delete(dirs: &Dirs, item: &Installed, uses: usize) -> Result<(), String> {
    if uses > 0 {
        return Err(format!("{} {} is in use", kind_label(item.kind), item.tag));
    }
    let source = pirita_core::catalogue::Source {
        name: String::new(),
        kind: item.kind,
        forge: pirita_core::catalogue::Forge::Github,
        repo: String::new(),
        asset: pirita_core::catalogue::Glob::new("*"),
        checksum: None,
        checksum_kind: pirita_core::catalogue::ChecksumKind::Sha512,
        source_tarball: false,
    };
    let path = install_dir(dirs, &source, &item.tag).ok_or_else(|| "bad name".to_owned())?;
    if item.kind == Kind::Winetricks {
        fs::remove_file(path).map_err(|e| e.to_string())
    } else {
        fs::remove_dir_all(path).map_err(|e| e.to_string())
    }
}

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Dxvk => "DXVK",
        Kind::Vkd3d => "VKD3D-Proton",
        Kind::Nvapi => "dxvk-nvapi",
        Kind::LatencyFlex => "LatencyFlex",
        Kind::Winetricks => "winetricks",
        Kind::Runner(_) => "",
    }
}

/// The installed, available and sources plates for components.
/// `uses` is how many bottles and programs use each installed item, in order.
pub fn page(
    cx: &ViewCx<'_>,
    catalog: &Catalog,
    available: &[Available],
    uses: &[usize],
    content_width: f32,
) -> View {
    let installed: Vec<View> = catalog
        .installed
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let origin = if item.origin == "Bottles" {
                copy::FROM_BOTTLES
            } else {
                ""
            };
            let line = super::runners::plate_line(
                Key::indexed("pirita-component", index as u64),
                "pirita-component",
                index as u64,
                &format!("{} {}", kind_label(item.kind), item.tag),
                origin,
                vec![icon_button(
                    delete_component_key(index),
                    "user-trash",
                    Label::owned(copy::delete_runner(&item.tag)),
                    uses.get(index).copied().unwrap_or(0) == 0,
                    cx,
                )],
                cx,
            );
            if uses.get(index).copied().unwrap_or(0) == 0 {
                super::ui::context(super::ui::menu_key("component", index), line)
            } else {
                line
            }
        })
        .collect();
    let installed = if installed.is_empty() {
        vec![super::runners::plate_line(
            Key::named("pirita-component-none"),
            "pirita-component-none",
            0,
            copy::COMPONENTS_INSTALLED_EMPTY,
            "",
            Vec::new(),
            cx,
        )]
    } else {
        installed
    };
    let installed_rows = installed.len();
    let sections = vec![
        (
            super::runners::plate_of("pirita-cinstalled", copy::INSTALLED, installed, cx),
            installed_rows,
        ),
        (
            super::runners::plate_of(
                "pirita-cavailable",
                copy::AVAILABLE,
                available_rows(cx, catalog, available),
                cx,
            ),
            available.len().max(1),
        ),
        (
            sources_plate(cx, catalog, false),
            super::runners::sources_count(catalog, false),
        ),
    ];
    celestina_app::page::cards("pirita-components", content_width, sections)
}
