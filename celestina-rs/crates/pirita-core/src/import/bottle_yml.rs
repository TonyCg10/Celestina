//! `bottle.yml` → `Bottle` + `Program`s. Keys follow Bottles' format; anything odd is a warning.
//!
//! Decisions: a program's `arguments` are used unless `arguments_enabled` is `false`
//! (an absent key counts as enabled, as in Bottles); `dxvk: true` on a program becomes
//! `Own(bottle's DXVK version)`; the nesting guard lives in `check_text`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use yaml_rust2::{Yaml, YamlLoader};

use super::{check_text, ImportError, ImportWarning, ImportedBottle};
use crate::{
    bottle::{Bottle, Dependency, DependencySource},
    ids::{BottleSlug, ProgramId},
    program::{Home, Program},
    runner::RunnerId,
    settings::{BaseSettings, Gamescope, ProgramSettings, Setting, Sync, Version},
};

/// Parameters that Pirita keeps as read-only text (see the plan's unmapped row).
const UNMAPPED_EXACT: &[&str] = &[
    "custom_dpi",
    "renderer",
    "decorated",
    "mouse_warp",
    "take_focus",
    "fullscreen_capture",
    "pulseaudio_latency",
    "hdr",
    "vkbasalt",
    "obsvkc",
    "d7vk",
    "dpi_scaling",
    "hidraw_devices",
    "use_runtime",
    "use_eac_runtime",
    "use_be_runtime",
    "use_steam_runtime",
    "sandbox",
    "winebridge",
    "eagle_tracing",
    "fixme_logs",
    "fsr_quality_mode",
];
const UNMAPPED_PREFIX: &[&str] = &["lsfg_vk", "vmtouch", "versioning"];

/// Parameters handled by `map_parameters`.
const MAPPED: &[&str] = &[
    "dxvk",
    "dxvk_nvapi",
    "vkd3d",
    "latencyflex",
    "mangohud",
    "mangohud_display_on_game_start",
    "gamemode",
    "gamescope",
    "gamescope_game_width",
    "gamescope_game_height",
    "gamescope_window_width",
    "gamescope_window_height",
    "gamescope_fps",
    "gamescope_fps_no_focus",
    "gamescope_scaling",
    "gamescope_borderless",
    "gamescope_fullscreen",
    "gamescope_custom_options",
    "sync",
    "fsr",
    "fsr_sharpening_strength",
    "discrete_gpu",
    "virtual_desktop",
    "virtual_desktop_res",
    "wayland",
    "frame_rate_limit",
];

/// Imports a bottle; `dir` is its folder in Bottles. Executables are checked with `Path::exists`.
pub fn read_bottle(yaml: &str, dir: &Path) -> Result<ImportedBottle, ImportError> {
    read_bottle_with(yaml, dir, |p| p.exists())
}

/// As `read_bottle`, with the existence check injected (tests, sandboxes).
pub fn read_bottle_with(
    yaml: &str,
    dir: &Path,
    exists: impl Fn(&Path) -> bool,
) -> Result<ImportedBottle, ImportError> {
    check_text(yaml)?;
    let docs = YamlLoader::load_from_str(yaml).map_err(|e| ImportError::Parse(e.to_string()))?;
    let root = docs.first().ok_or(ImportError::Shape("empty document"))?;
    if root.as_hash().is_none() {
        return Err(ImportError::Shape("top level is not a map"));
    }
    let mut warnings = Vec::new();

    let name = text(&root["Name"])
        .filter(|n| !n.is_empty())
        .or_else(|| dir.file_name().and_then(|n| n.to_str()).map(str::to_owned))
        .unwrap_or_else(|| "Bottle".to_owned());
    let mut bottle = Bottle::new(&name);
    bottle.slug = BottleSlug::from_name(&name);
    bottle.windows = text(&root["Windows"]).unwrap_or_default();

    let runner_name = text(&root["Runner"]).unwrap_or_default();
    let dxvk = text(&root["DXVK"]).filter(|v| !v.is_empty());
    let vkd3d = text(&root["VKD3D"]).filter(|v| !v.is_empty());
    bottle.base.runner = RunnerId(runner_name.clone());

    map_parameters(
        &root["Parameters"],
        &dxvk,
        &vkd3d,
        &mut bottle.base,
        &mut warnings,
    );
    bottle.base.env = string_map(
        &root["Environment_Variables"],
        "Environment_Variables",
        &mut warnings,
    );
    bottle.base.dll_overrides = string_map(&root["DLL_Overrides"], "DLL_Overrides", &mut warnings);
    if let Some(list) = root["Installed_Dependencies"].as_vec() {
        for item in list {
            match text(item) {
                Some(n) if !n.is_empty() => bottle.dependencies.push(Dependency {
                    name: n,
                    source: DependencySource::Bottles,
                }),
                _ => warnings.push(ImportWarning::bottle(
                    "dependency entry is not text; skipped",
                )),
            }
        }
    }

    let mut programs = Vec::new();
    if let Some(map) = root["External_Programs"].as_hash() {
        for (key, entry) in map {
            let Some(id) = key.as_str().filter(|k| !k.is_empty()) else {
                warnings.push(ImportWarning::bottle("program key is not text; skipped"));
                continue;
            };
            let id = ProgramId(id.to_owned());
            if let Some(p) = read_program(
                &id,
                entry,
                &bottle,
                dxvk.as_deref(),
                vkd3d.as_deref(),
                &exists,
                &mut warnings,
            ) {
                programs.push(p);
            }
        }
    }
    super::group_launchers(&mut programs);

    Ok(ImportedBottle {
        bottle,
        programs,
        runner_name,
        dxvk,
        vkd3d,
        covers: Vec::new(),
        warnings,
    })
}

fn text(y: &Yaml) -> Option<String> {
    match y {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

fn num<T: TryFrom<i64>>(y: &Yaml) -> Option<T> {
    y.as_i64().and_then(|i| T::try_from(i).ok())
}

fn string_map(y: &Yaml, what: &str, warnings: &mut Vec<ImportWarning>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(map) = y.as_hash() else {
        if !matches!(y, Yaml::BadValue | Yaml::Null) {
            warnings.push(ImportWarning::bottle(format!(
                "{what} is not a map; skipped"
            )));
        }
        return out;
    };
    for (k, v) in map {
        match (text(k), text(v)) {
            (Some(k), Some(v)) => {
                out.insert(k, v);
            }
            _ => warnings.push(ImportWarning::bottle(format!(
                "{what} entry is not text; skipped"
            ))),
        }
    }
    out
}

fn resolution(s: &str) -> Option<(u16, u16)> {
    let (w, h) = s.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn parse_sync(s: &str) -> Option<Sync> {
    match s {
        "wine" => Some(Sync::Wine),
        "esync" => Some(Sync::Esync),
        "fsync" => Some(Sync::Fsync),
        "ntsync" => Some(Sync::Ntsync),
        _ => None,
    }
}

fn map_parameters(
    params: &Yaml,
    dxvk: &Option<String>,
    vkd3d: &Option<String>,
    base: &mut BaseSettings,
    warnings: &mut Vec<ImportWarning>,
) {
    let Some(map) = params.as_hash() else {
        if !matches!(params, Yaml::BadValue | Yaml::Null) {
            warnings.push(ImportWarning::bottle("Parameters is not a map; skipped"));
        }
        return;
    };
    let flag = |k: &str| params[k].as_bool().unwrap_or(false);
    base.dxvk = if flag("dxvk") {
        dxvk.clone().map(Version)
    } else {
        None
    };
    base.vkd3d = if flag("vkd3d") {
        vkd3d.clone().map(Version)
    } else {
        None
    };
    base.nvapi = flag("dxvk_nvapi");
    base.latencyflex = flag("latencyflex");
    base.mangohud = flag("mangohud");
    base.mangohud_on_start = flag("mangohud_display_on_game_start");
    base.gamemode = flag("gamemode");
    base.fsr = flag("fsr");
    base.discrete_gpu = flag("discrete_gpu");
    base.wayland = flag("wayland");
    base.fsr_sharpness = num::<u8>(&params["fsr_sharpening_strength"])
        .unwrap_or(0)
        .min(20);
    base.frame_rate_limit = num::<u16>(&params["frame_rate_limit"]).unwrap_or(0);
    if let Some(s) = params["sync"].as_str() {
        match parse_sync(s) {
            Some(v) => base.sync = v,
            None => warnings.push(ImportWarning::bottle(format!(
                "unknown sync {s:?}; kept default"
            ))),
        }
    }
    base.gamescope = Gamescope {
        on: flag("gamescope"),
        game: (
            num(&params["gamescope_game_width"]).unwrap_or(0),
            num(&params["gamescope_game_height"]).unwrap_or(0),
        ),
        window: (
            num(&params["gamescope_window_width"]).unwrap_or(0),
            num(&params["gamescope_window_height"]).unwrap_or(0),
        ),
        fps: num(&params["gamescope_fps"]).unwrap_or(0),
        fps_unfocused: num(&params["gamescope_fps_no_focus"]).unwrap_or(0),
        integer_scaling: flag("gamescope_scaling"),
        borderless: flag("gamescope_borderless"),
        fullscreen: flag("gamescope_fullscreen"),
        extra: text(&params["gamescope_custom_options"]).unwrap_or_default(),
    };
    if flag("virtual_desktop") {
        base.virtual_desktop = Some(
            params["virtual_desktop_res"]
                .as_str()
                .and_then(resolution)
                .unwrap_or((1280, 720)),
        );
    }

    for (k, v) in map {
        let Some(key) = k.as_str() else {
            warnings.push(ImportWarning::bottle("Parameters key is not text; skipped"));
            continue;
        };
        if MAPPED.contains(&key) {
            continue;
        }
        let kept =
            UNMAPPED_EXACT.contains(&key) || UNMAPPED_PREFIX.iter().any(|p| key.starts_with(p));
        match (kept, text(v)) {
            (true, Some(value)) => {
                base.unmapped.insert(key.to_owned(), value);
            }
            (true, None) => {
                warnings.push(ImportWarning::bottle(format!(
                    "Parameters.{key} is not a scalar; skipped"
                )));
            }
            (false, _) => warnings.push(ImportWarning::bottle(format!(
                "unknown Parameters.{key}; skipped"
            ))),
        }
    }
}

fn read_program(
    id: &ProgramId,
    entry: &Yaml,
    bottle: &Bottle,
    dxvk: Option<&str>,
    vkd3d: Option<&str>,
    exists: &impl Fn(&Path) -> bool,
    warnings: &mut Vec<ImportWarning>,
) -> Option<Program> {
    if entry.as_hash().is_none() {
        warnings.push(ImportWarning::program(
            id,
            "program entry is not a map; skipped",
        ));
        return None;
    }
    if entry["removed"].as_bool() == Some(true) {
        return None;
    }
    let folder = text(&entry["folder"]).filter(|f| !f.is_empty());
    let exe = match text(&entry["path"]).filter(|p| !p.is_empty()) {
        Some(p) => PathBuf::from(p),
        None => match (
            &folder,
            text(&entry["executable"]).filter(|e| !e.is_empty()),
        ) {
            (Some(f), Some(e)) => Path::new(f).join(e),
            _ => {
                warnings.push(ImportWarning::program(
                    id,
                    "program has no executable path; skipped",
                ));
                return None;
            }
        },
    };
    let name = text(&entry["name"])
        .filter(|n| !n.is_empty())
        .or_else(|| exe.file_stem().and_then(|s| s.to_str()).map(str::to_owned))
        .unwrap_or_else(|| id.0.clone());
    let args = if entry["arguments_enabled"].as_bool() == Some(false) {
        String::new()
    } else {
        text(&entry["arguments"]).unwrap_or_default()
    };
    let broken = !exists(&exe);
    if broken {
        warnings.push(ImportWarning::program(
            id,
            format!("executable {} does not exist", exe.display()),
        ));
    }

    let mut s = ProgramSettings::default();
    let on_off = |y: &Yaml| y.as_bool();
    if let Some(b) = on_off(&entry["dxvk"]) {
        s.dxvk = component(b, dxvk, id, "dxvk", warnings);
    }
    if let Some(b) = on_off(&entry["vkd3d"]) {
        s.vkd3d = component(b, vkd3d, id, "vkd3d", warnings);
    }
    if let Some(b) = on_off(&entry["dxvk_nvapi"]) {
        s.nvapi = Setting::Own(b);
    }
    if let Some(b) = on_off(&entry["gamemode"]) {
        s.gamemode = Setting::Own(b);
    }
    if let Some(b) = on_off(&entry["fsr"]) {
        s.fsr = Setting::Own(b);
    }
    if let Some(b) = on_off(&entry["latencyflex"]) {
        s.latencyflex = Setting::Own(b);
    }
    if let Some(b) = on_off(&entry["discrete_gpu"]) {
        s.discrete_gpu = Setting::Own(b);
    }
    if let Some(b) = on_off(&entry["gamescope"]) {
        s.gamescope = Setting::Own(Gamescope {
            on: b,
            ..bottle.base.gamescope.clone()
        });
    }
    if let Some(v) = entry["sync"].as_str() {
        match parse_sync(v) {
            Some(sync) => s.sync = Setting::Own(sync),
            None => warnings.push(ImportWarning::program(
                id,
                format!("unknown sync {v:?}; inherited"),
            )),
        }
    }
    if let Some(b) = on_off(&entry["virtual_desktop"]) {
        s.virtual_desktop = Setting::Own(if b {
            Some(bottle.base.virtual_desktop.unwrap_or((1280, 720)))
        } else {
            None
        });
    }
    s.env = string_map(&entry["environment"], "environment", warnings);

    Some(Program {
        id: id.clone(),
        name,
        exe,
        cwd: folder.map(PathBuf::from),
        args,
        cover: None,
        cover_origin: None,
        icon: None,
        secondary: Vec::new(),
        home: Home::Bottle(bottle.slug.clone()),
        settings: s,
        broken,
    })
}

fn component(
    on: bool,
    version: Option<&str>,
    id: &ProgramId,
    what: &str,
    warnings: &mut Vec<ImportWarning>,
) -> Setting<Option<Version>> {
    if !on {
        return Setting::Own(None);
    }
    match version {
        Some(v) => Setting::Own(Some(Version(v.to_owned()))),
        None => {
            warnings.push(ImportWarning::program(
                id,
                format!("{what} on but the bottle names no version; inherited"),
            ));
            Setting::Inherit
        }
    }
}
