//! The compositor's share of the material: `~/.config/niri/celestina-material.kdl`,
//! `background-effect` rules for the suite's windows and layer surfaces, and the
//! `screen-corners` block. Written only here.

use std::path::{Path, PathBuf};

use celestina_core::atomic_file;
use celestina_core::xdg;
use celestina_tokens::material as token;
use celestina_tokens::{Density, Metrics, Roundness};

use crate::material::{number, Halo, Liquid, Material, Plates};
use crate::{ScreenCorners, SettingsError};

/// The suite's layer namespaces that carry the material (not lock, greeter,
/// wallpaper or the kept windows, which have their own rule).
const LAYER_NAMESPACES: &str = "^celestina-(panel|panel-menu|panel-child-menu|overlay|toasts|osd|keymap|dense-glass|polkit-prompt|keyring-prompt|nm-secret|access-prompt|overview)$|^pirita-centre$";

/// `$XDG_CONFIG_HOME/niri/celestina-material.kdl`.
#[must_use]
pub fn niri_material_path() -> Option<PathBuf> {
    xdg::config_home().map(|home| home.join("niri").join("celestina-material.kdl"))
}

fn passes(value: f32) -> String {
    format!("{value:.0}")
}

/// A `background-effect` block whose node sits `depth` levels in.
fn effect(liquid: &Liquid, plates: &Plates, plate_radius: f32, depth: usize) -> String {
    let (refraction, contrast) = (&liquid.refraction, &liquid.contrast);
    let lines = [
        "blur true".to_owned(),
        "xray false".to_owned(),
        format!("passes {}", passes(liquid.passes)),
        format!("offset {}", number(liquid.offset)),
        format!("saturation {}", number(liquid.saturation)),
        format!("brightness {}", number(liquid.brightness)),
        format!("refraction {}", number(refraction.reach)),
        format!("refraction-band {}", number(refraction.band)),
        format!("refraction-thin {}", number(refraction.thin_factor)),
        format!("knee {}", contrast.knee_enabled),
        format!("knee-start {}", number(contrast.knee_start)),
        format!("knee-ceiling {}", number(contrast.knee_ceiling)),
        format!("plate-passes {}", passes(plates.passes)),
        format!("plate-offset {}", number(plates.offset)),
        format!("plate-saturation {}", number(plates.saturation)),
        format!("plate-brightness {}", number(plates.brightness)),
        format!("plate-radius {}", number(plate_radius)),
    ];
    let pad = "    ".repeat(depth);
    let mut block = format!("{pad}background-effect {{\n");
    for line in lines {
        block.push_str(&format!("{pad}    {line}\n"));
    }
    block.push_str(&format!("{pad}}}\n"));
    block
}

/// The rule's effect for its surface and, in `popups`, for the popups it opens
/// (the compositor reads the popups' effect from there).
fn effects(liquid: &Liquid, plates: &Plates, plate_radius: f32) -> String {
    format!(
        "{}\n    popups {{\n{}    }}\n",
        effect(liquid, plates, plate_radius, 1),
        effect(liquid, plates, plate_radius, 2)
    )
}

/// The panel's rule for the halo behind its menus. It comes after the shell's own rule, which
/// it adds to. Needs a compositor that knows `falloff-from "shapes"`.
fn halo_rule(halo: &Halo) -> String {
    format!(
        "layer-rule {{\n\
         \x20   match namespace=\"^celestina-panel$\"\n\
         \n\
         \x20   background-effect {{\n\
         \x20       falloff-from \"shapes\"\n\
         \x20       falloff-inner {}\n\
         \x20       falloff-outer {}\n\
         \x20       falloff-blur {}\n\
         \x20       falloff-shadow {}\n\
         \x20   }}\n\
         }}\n",
        number(token::halo::FROM),
        number(halo.reach),
        number(halo.blur),
        number(halo.shadow),
    )
}

/// The block that curves the screen's corners; nothing while they are straight,
/// because a compositor without it rejects the whole configuration.
fn corners_block(corners: ScreenCorners) -> String {
    let radius = corners.radius.get();
    if radius == 0 {
        return String::new();
    }
    let fullscreen = if corners.over_fullscreen {
        "    over-fullscreen\n"
    } else {
        ""
    };
    format!("\nscreen-corners {{\n    radius {radius}\n{fullscreen}}}\n")
}

/// The file's text for `material` (values clamped first) at `roundness`, with the
/// screen's `corners`. The radii do not depend on the density.
#[must_use]
pub fn render_niri_material(
    material: &Material,
    roundness: Roundness,
    corners: ScreenCorners,
) -> String {
    let material = material.clone().clamped();
    let radius = Metrics::of(Density::Normal, roundness).radius;
    let windows = Liquid {
        passes: material.glass.passes,
        offset: material.glass.offset,
        saturation: material.glass.saturation,
        brightness: material.glass.brightness,
        refraction: material.refraction.clone(),
        contrast: material.contrast.clone(),
    };
    let window_effect = effects(&windows, &material.plates, radius.plate);
    let layer_effect = effects(&material.shell, &material.plates, radius.plate);
    format!(
        "// Generated by Cuprita (celestina-settings). Do not edit: changes are overwritten.\n\
         // Include it once from config.kdl: include \"celestina-material.kdl\" optional=true\n\
         \n\
         window-rule {{\n\
         \x20   match app-id=r#\"^org\\.celestina\\.\"#\n\
         \x20   geometry-corner-radius {radius}\n\
         \n\
         {window_effect}}}\n\
         \n\
         layer-rule {{\n\
         \x20   match namespace=\"{LAYER_NAMESPACES}\"\n\
         \n\
         {layer_effect}}}\n\
         \n\
         {halo}{corners}",
        halo = halo_rule(&material.halo),
        corners = corners_block(corners),
        radius = number(radius.window),
    )
}

/// Writes the compositor's file at the default path.
///
/// # Errors
///
/// [`SettingsError::NoConfigHome`] without a configuration directory; otherwise as
/// [`write_niri_material_to`].
pub fn write_niri_material(
    material: &Material,
    roundness: Roundness,
    corners: ScreenCorners,
) -> Result<(), SettingsError> {
    let path = niri_material_path().ok_or(SettingsError::NoConfigHome)?;
    write_niri_material_to(&path, material, roundness, corners)
}

/// Writes the file at `path`, atomically, and only when its text changes (niri
/// reloads on every write). The directory must already exist: no niri, no file.
///
/// # Errors
///
/// [`SettingsError::Write`] when the directory is missing or the bytes cannot be published.
pub fn write_niri_material_to(
    path: &Path,
    material: &Material,
    roundness: Roundness,
    corners: ScreenCorners,
) -> Result<(), SettingsError> {
    let text = render_niri_material(material, roundness, corners);
    if path.parent().is_some_and(|parent| !parent.is_dir()) {
        return Err(SettingsError::Write {
            path: path.to_owned(),
            source: std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "the niri directory is missing",
            ),
        });
    }
    if matches!(atomic_file::read_bounded(path, 64 * 1024), Ok(Some(old)) if old == text.as_bytes())
    {
        return Ok(());
    }
    atomic_file::replace(path, text.as_bytes()).map_err(|source| SettingsError::Write {
        path: path.to_owned(),
        source,
    })
}
