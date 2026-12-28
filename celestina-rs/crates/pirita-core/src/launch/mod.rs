//! The launch command of a program: environment, wrappers, DLL installs and
//! registry edits, as Bottles builds them for a runner used as plain Wine
//! (the plan's "Launch mapping" table). Pure: the watcher carries it out.
//!
//! Prefix-wide state (component DLLs and their registry overrides) follows
//! the bottle's own settings, so programs sharing a prefix do not flip it on
//! each other; a program that differs gets `WINEDLLOVERRIDES` entries that
//! beat the registry for its run alone. The Wayland driver and the virtual
//! desktop follow the program's effective settings; `applied_registry`
//! keeps their import to the runs that change them.

pub mod dlls;
pub mod env;
pub mod native;
pub mod registry;
pub mod sync;
pub mod wrap;

#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::program::Program;
use crate::settings::{resolve, BaseSettings, Effective, Sync, Version};

pub use dlls::{Component, DllInstall};
pub use env::{prefix_env, Env, INHERITED, TOKEN_VAR};
pub use native::{plan_native, NativeCtx};
pub use registry::{needs_import, record, reg_file, RegEdit};
pub use sync::FileSync;
pub use wrap::split_words;

use dlls::{installs, override_entry};

/// Where a runner's Wine lives. `dist` is `<runner>/files` or
/// `<runner>/dist` for a Proton tree, the runner's folder for Wine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunnerLayout {
    pub dist: PathBuf,
    pub is_proton: bool,
    /// `<dist>/bin/wine64` when present, else `<dist>/bin/wine`.
    pub wine: PathBuf,
    pub wineserver: PathBuf,
    /// The runner's library folders that exist (`lib`, `lib64`,
    /// `lib/wine/x86_64-unix`, `lib/wine/i386-unix`), for `LD_LIBRARY_PATH`.
    pub lib_dirs: Vec<PathBuf>,
}

/// The library folders `LD_LIBRARY_PATH` takes from a runner, in order.
pub const RUNNER_LIB_DIRS: &[&str] =
    &["lib", "lib64", "lib/wine/x86_64-unix", "lib/wine/i386-unix"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gpu {
    #[default]
    Amd,
    Intel,
    Nvidia,
}

/// The wrappers found on the host's `PATH`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostTools {
    pub gamescope: Option<PathBuf>,
    pub gamemoderun: Option<PathBuf>,
    pub mangohud: Option<PathBuf>,
}

/// The installed component folders a launch may take DLLs from: DXVK and
/// VKD3D-Proton by version (`components/<kind>/<version>`), dxvk-nvapi and
/// LatencyFleX as the one chosen (the newest installed).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Components {
    pub root: PathBuf,
    pub nvapi: Option<PathBuf>,
    pub latencyflex: Option<PathBuf>,
}

impl Components {
    pub fn dxvk(&self, version: &Version) -> PathBuf {
        self.root.join("dxvk").join(&version.0)
    }

    pub fn vkd3d(&self, version: &Version) -> PathBuf {
        self.root.join("vkd3d").join(&version.0)
    }
}

/// What the plan needs from outside the program's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchCtx {
    pub prefix: PathBuf,
    /// The bottle's (or loose program's) folder: `cache/` lives there.
    pub bottle_dir: PathBuf,
    pub runner: RunnerLayout,
    pub host_env: Vec<(String, String)>,
    /// `WAYLAND_DISPLAY` is set in the session.
    pub wayland_display: bool,
    /// `/dev/ntsync` is readable and the runner's `wineserver` knows it.
    pub ntsync: bool,
    pub gpu: Gpu,
    /// The value of `PIRITA_RUN` for this launch.
    pub token: String,
    pub tools: HostTools,
    pub components: Components,
}

/// Something the launch could not honour; the game still starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    MissingTool(&'static str),
    /// A component is on but not installed; its DLLs are not copied.
    MissingComponent(Component),
    /// The program's own DXVK or VKD3D version is not its bottle's: the
    /// shared prefix gets the program's DLLs.
    PrefixComponentChanged(Component),
    /// The person's argument text has an open quote; split on blanks.
    UnbalancedQuotes(&'static str),
}

/// Everything a run needs, in the order the watcher applies it: prefix
/// preparation, DLL copies, registry import, then `argv` under `env` in
/// `cwd`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchPlan {
    pub argv: Vec<OsString>,
    /// The leading words of `argv` that run outside the sandbox: gamescope
    /// and its options up to `--`; the rest is wrapped in `bwrap`.
    pub outside: usize,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
    pub dll_installs: Vec<DllInstall>,
    pub proton_sync: Vec<FileSync>,
    pub registry: Vec<RegEdit>,
    pub warnings: Vec<Warning>,
}

/// The launch of `program` whose home's settings are `base`.
pub fn plan(base: &BaseSettings, program: &Program, ctx: &LaunchCtx) -> LaunchPlan {
    let e = resolve(base, &program.settings);
    let mut parts = Parts {
        env: prefix_env(&ctx.host_env, &ctx.runner, &ctx.prefix),
        overrides: e
            .dll_overrides
            .iter()
            .map(|(dll, value)| format!("{dll}={value}"))
            .collect(),
        registry: Vec::new(),
        dll_installs: Vec::new(),
        warnings: Vec::new(),
    };
    // The person's variables (bottle's, then program's) win over every
    // default below; the token is set last because liveness depends on it.
    for (name, value) in &e.env {
        parts.env.set(name, value.clone());
    }
    components(base, &e, ctx, &mut parts);
    parts.overrides.push("winemenubuilder=".to_owned());
    let overrides = parts.overrides.join(";");
    parts.env.or_set("WINEDLLOVERRIDES", overrides);
    rules(&e, ctx, &mut parts);
    let Parts {
        mut env,
        registry,
        dll_installs,
        mut warnings,
        ..
    } = parts;
    let proton_sync = if ctx.runner.is_proton {
        sync::proton_sync(&ctx.runner.dist, &ctx.prefix)
    } else {
        Vec::new()
    };

    let args = wrap::words_or_warn(&program.args, "arguments", &mut warnings);
    let desktop = e.virtual_desktop.map(|size| (program.id.0.as_str(), size));
    let (mut argv, outside) = wrap::wrappers(&e, &ctx.tools, &mut warnings);
    argv.extend(wrap::wine_command(
        &ctx.runner.wine,
        &program.exe,
        args,
        desktop,
    ));
    env.set(TOKEN_VAR, ctx.token.clone());

    LaunchPlan {
        argv,
        outside,
        env: env.into_vec(),
        cwd: program.working_dir(),
        dll_installs,
        proton_sync,
        registry,
        warnings,
    }
}

/// What `plan` assembles before the command line.
struct Parts {
    env: Env,
    overrides: Vec<String>,
    registry: Vec<RegEdit>,
    dll_installs: Vec<DllInstall>,
    warnings: Vec<Warning>,
}

/// DXVK, VKD3D-Proton, dxvk-nvapi and LatencyFleX: the prefix gets what its
/// bottle asks for (copies and `native,builtin` in the registry); a program
/// that differs gets `n,b` or `b` for its own run.
fn components(base: &BaseSettings, e: &Effective, ctx: &LaunchCtx, parts: &mut Parts) {
    let versioned = [
        (Component::Dxvk, base.dxvk.as_ref(), e.dxvk.as_ref()),
        (Component::Vkd3d, base.vkd3d.as_ref(), e.vkd3d.as_ref()),
    ];
    for (component, bottle, program) in versioned {
        let dir = |version: &Version| match component {
            Component::Vkd3d => ctx.components.vkd3d(version),
            _ => ctx.components.dxvk(version),
        };
        // The prefix holds the bottle's version; a program's other version
        // replaces it in the shared prefix, which the person is told.
        if let Some(version) = program.or(bottle) {
            if bottle.is_some_and(|b| program.is_some_and(|p| p != b)) {
                parts
                    .warnings
                    .push(Warning::PrefixComponentChanged(component));
            }
            parts
                .dll_installs
                .extend(installs(component, &dir(version), &ctx.prefix));
        }
        prefix_and_program(component, bottle.is_some(), program.is_some(), parts);
    }
    let flagged = [
        (
            Component::Nvapi,
            base.nvapi,
            e.nvapi,
            ctx.components.nvapi.as_ref(),
        ),
        (
            Component::LatencyFlex,
            base.latencyflex,
            e.latencyflex,
            ctx.components.latencyflex.as_ref(),
        ),
    ];
    for (component, bottle, program, dir) in flagged {
        if program || bottle {
            match dir {
                Some(dir) => parts
                    .dll_installs
                    .extend(installs(component, dir, &ctx.prefix)),
                None => parts.warnings.push(Warning::MissingComponent(component)),
            }
        }
        prefix_and_program(component, bottle, program, parts);
    }
    let env = &mut parts.env;

    if e.dxvk.is_some() {
        let cache = |tail: &str| env::path_text(&ctx.bottle_dir.join("cache").join(tail));
        env.or_set("WINE_LARGE_ADDRESS_AWARE", "1");
        env.or_set("DXVK_SHADER_CACHE_PATH", cache("dxvk_shader"));
        env.or_set("STAGING_SHARED_MEMORY", "1");
        env.or_set("__GL_SHADER_DISK_CACHE", "1");
        env.or_set("__GL_SHADER_DISK_CACHE_PATH", cache("gl_shader"));
        env.or_set("MESA_SHADER_CACHE_DIR", cache("mesa_shader"));
    }
    if e.vkd3d.is_some() {
        env.or_set(
            "VKD3D_SHADER_CACHE_PATH",
            env::path_text(&ctx.bottle_dir.join("cache/vkd3d_shader")),
        );
    }
    if e.nvapi {
        env.or_set("DXVK_NVAPIHACK", "0");
        env.or_set("DXVK_ENABLE_NVAPI", "1");
    }
    match (e.latencyflex, &ctx.components.latencyflex) {
        (true, Some(lfx)) => {
            env.or_set("LFX", "1");
            env.append(
                "VK_ADD_LAYER_PATH",
                &env::path_text(&lfx.join("layer/usr/share/vulkan/implicit_layer.d")),
                ":",
            );
            env.append(
                "LD_LIBRARY_PATH",
                &env::path_text(&lfx.join("layer/usr/lib/x86_64-linux-gnu")),
                ":",
            );
        }
        (true, None) => {}
        (false, _) => env.or_set("DISABLE_LFX", "1"),
    }
}

/// The registry follows the bottle; the program's difference goes to its
/// own `WINEDLLOVERRIDES`.
fn prefix_and_program(component: Component, bottle: bool, program: bool, parts: &mut Parts) {
    for dll in component.dlls() {
        parts.registry.push(if bottle {
            RegEdit::set(registry::DLL_OVERRIDES, dll, "native,builtin")
        } else {
            RegEdit::delete(registry::DLL_OVERRIDES, dll)
        });
    }
    match (bottle, program) {
        (true, false) => parts.overrides.push(override_entry(component.dlls(), "b")),
        (false, true) => parts
            .overrides
            .push(override_entry(component.dlls(), "n,b")),
        _ => {}
    }
}

/// The rules of the plan's table that only touch the environment and the
/// driver and desktop registry values.
fn rules(e: &Effective, ctx: &LaunchCtx, parts: &mut Parts) {
    let Parts { env, registry, .. } = parts;
    if e.frame_rate_limit > 0 {
        let n = e.frame_rate_limit;
        env.append(
            "DXVK_CONFIG",
            &format!("dxgi.maxFrameRate = {n}; d3d9.maxFrameRate = {n}"),
            "; ",
        );
        env.or_set("VKD3D_FRAME_RATE", n.to_string());
    }
    if e.discrete_gpu {
        discrete_gpu(env, ctx.gpu);
    }
    let fsync = |env: &mut Env| {
        env.or_set("WINEFSYNC", "1");
        env.or_set("PROTON_NO_NTSYNC", "1");
    };
    match e.sync {
        Sync::Esync => env.or_set("WINEESYNC", "1"),
        Sync::Fsync => fsync(env),
        Sync::Ntsync | Sync::Wine if ctx.ntsync => env.or_set("WINENTSYNC", "1"),
        Sync::Ntsync => fsync(env),
        Sync::Wine => {}
    }
    if e.wayland {
        registry.push(RegEdit::set(registry::DRIVERS, "Graphics", "x11,wayland"));
        if ctx.wayland_display {
            env.or_set("WINE_USE_EGL", "1");
            env.remove("DISPLAY");
            if ctx.runner.is_proton {
                let set = env
                    .get("WINEDLLOVERRIDES")
                    .map(str::to_owned)
                    .unwrap_or_default();
                let joined = if set.is_empty() {
                    "winex11.drv=d;winewayland.drv=b".to_owned()
                } else {
                    format!("{set};winex11.drv=d;winewayland.drv=b")
                };
                env.set("WINEDLLOVERRIDES", joined);
                env.or_set("WINE_DISABLE_FULLSCREEN_HACK", "1");
                env.or_set("WINE_MOVE_HACK", "1");
                env.or_set("PROTON_USE_XALIA", "0");
                env.or_set("PROTON_NO_STEAMINPUT", "1");
            }
        }
    } else {
        registry.push(RegEdit::delete(registry::DRIVERS, "Graphics"));
    }
    mangohud(env, e, &ctx.tools);
    match e.virtual_desktop {
        Some((width, height)) => {
            registry.push(RegEdit::set(registry::EXPLORER, "Desktop", "Default"));
            registry.push(RegEdit::set(
                registry::EXPLORER_DESKTOPS,
                "Default",
                &format!("{width}x{height}"),
            ));
        }
        None => registry.push(RegEdit::delete(registry::EXPLORER, "Desktop")),
    }
}

/// What [`discrete_gpu`] sets.
const GPU_VARS: [&str; 4] = [
    "DRI_PRIME",
    "__NV_PRIME_RENDER_OFFLOAD",
    "__GLX_VENDOR_LIBRARY_NAME",
    "__VK_LAYER_NV_optimus",
];

/// The variables that move a game to the discrete GPU of `gpu`'s vendor.
fn discrete_gpu(env: &mut Env, gpu: Gpu) {
    match gpu {
        Gpu::Amd | Gpu::Intel => env.or_set("DRI_PRIME", "1"),
        Gpu::Nvidia => {
            env.or_set("__NV_PRIME_RENDER_OFFLOAD", "1");
            env.or_set("__GLX_VENDOR_LIBRARY_NAME", "nvidia");
            env.or_set("__VK_LAYER_NV_optimus", "NVIDIA_only");
        }
    }
}

/// MangoHud's variables; gamescope draws its own with `--mangoapp`.
fn mangohud(env: &mut Env, e: &Effective, tools: &HostTools) {
    if e.mangohud && !(e.gamescope.on && tools.gamescope.is_some()) {
        env.or_set("MANGOHUD", "1");
        env.or_set("MANGOHUD_DLSYM", "1");
    }
    if e.mangohud && !e.mangohud_on_start {
        env.or_set("MANGOHUD_CONFIG", "read_cfg,no_display");
    }
}

/// One step of creating a prefix with `runner`, as Bottles does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Run `argv` with these variables over [`prefix_env`]'s.
    Run {
        argv: Vec<OsString>,
        env: Vec<(String, String)>,
    },
    /// Wait until every path exists (the first `wineboot` returns early).
    WaitFor { paths: Vec<PathBuf> },
    /// Replace the links Wine makes from `drive_c/users/<user>/<name>` to the
    /// person's own folders with empty folders.
    UnlinkHome { names: &'static [&'static str] },
}

/// The home folders Wine links into a new prefix.
pub const HOME_LINKS: &[&str] = &[
    "Desktop",
    "Documents",
    "Downloads",
    "Music",
    "Pictures",
    "Videos",
];

/// `wineboot -i` without the menu builder and Mono, wait for the prefix's
/// registry and `kernel32.dll`, unlink the home folders, `wineboot -u`.
pub fn new_prefix_steps(runner: &RunnerLayout, prefix: &Path) -> Vec<Step> {
    let wine = || OsString::from(runner.wine.as_os_str());
    vec![
        Step::Run {
            argv: vec![wine(), "wineboot".into(), "-i".into()],
            env: vec![(
                "WINEDLLOVERRIDES".to_owned(),
                "winemenubuilder=d;mscoree=d".to_owned(),
            )],
        },
        Step::WaitFor {
            paths: vec![
                prefix.join("system.reg"),
                prefix.join("user.reg"),
                prefix.join("drive_c/windows/system32/kernel32.dll"),
            ],
        },
        Step::UnlinkHome { names: HOME_LINKS },
        Step::Run {
            argv: vec![wine(), "wineboot".into(), "-u".into()],
            env: Vec::new(),
        },
    ]
}
