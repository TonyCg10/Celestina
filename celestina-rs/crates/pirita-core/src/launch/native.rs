//! The launch of a native Linux program (ELF, script, AppImage): no runner,
//! prefix, registry or DLLs; only the wrappers and the environment.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::program::Program;
use crate::settings::{resolve, BaseSettings};

use super::{wrap, Env, Gpu, HostTools, LaunchPlan, INHERITED, TOKEN_VAR};

/// What a native launch needs from outside the program's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCtx {
    /// The program's private home (`<program folder>/home`), its `HOME` when
    /// isolated.
    pub home: PathBuf,
    pub host_env: Vec<(String, String)>,
    pub gpu: Gpu,
    /// The value of `PIRITA_RUN` for this launch.
    pub token: String,
    pub tools: HostTools,
    /// A folder whose `xdg-open` drops the token, so that what the program
    /// opens (a browser) is not closed or timed with it.
    pub openers: Option<PathBuf>,
}

/// The launch of the native `program`. `head` is the start of its file (core
/// does no IO): without an ELF or `#!` start it runs with `bash`.
///
/// Unisolated it takes the person's whole environment; isolated, only what a
/// sandbox may see ([`INHERITED`]), with its private home as `HOME`.
pub fn plan_native(
    base: &BaseSettings,
    program: &Program,
    ctx: &NativeCtx,
    head: &[u8],
) -> LaunchPlan {
    let mut e = resolve(base, &program.settings);
    // A native program has no "MangoHud on start" switch: on means shown.
    e.mangohud_on_start = true;
    let mut env = Env::default();
    for (name, value) in &ctx.host_env {
        // A switch that is on beats what the session already says.
        let switched = (e.discrete_gpu && super::GPU_VARS.contains(&name.as_str()))
            || (e.mangohud && matches!(name.as_str(), "MANGOHUD" | "MANGOHUD_DLSYM"));
        if switched {
            continue;
        }
        // The configuration folder of the real home is not the private one's.
        if !e.isolate || (INHERITED.contains(&name.as_str()) && name != "XDG_CONFIG_HOME") {
            env.set(name, value.clone());
        }
    }
    if e.isolate {
        env.set("HOME", super::env::path_text(&ctx.home));
        // An AppImage mounts itself with FUSE, which the sandbox has not.
        env.set("APPIMAGE_EXTRACT_AND_RUN", "1");
    }
    for (name, value) in &e.env {
        env.set(name, value.clone());
    }
    if let (false, Some(openers)) = (e.isolate, &ctx.openers) {
        let rest = env.get("PATH").unwrap_or("/usr/bin:/bin");
        let path = format!("{}:{rest}", super::env::path_text(openers));
        env.set("PATH", path);
    }
    if e.discrete_gpu {
        super::discrete_gpu(&mut env, ctx.gpu);
    }
    super::mangohud(&mut env, &e, &ctx.tools);
    env.set(TOKEN_VAR, ctx.token.clone());

    let mut warnings = Vec::new();
    let args = wrap::words_or_warn(&program.args, "arguments", &mut warnings);
    let (mut argv, outside) = wrap::wrappers(&e, &ctx.tools, &mut warnings);
    if !(head.starts_with(b"\x7fELF") || head.starts_with(b"#!")) {
        argv.push("bash".into());
    }
    argv.push(program.exe.clone().into());
    argv.extend(args.into_iter().map(OsString::from));

    LaunchPlan {
        argv,
        outside,
        env: env.into_vec(),
        cwd: program.working_dir(),
        dll_installs: Vec::new(),
        proton_sync: Vec::new(),
        registry: Vec::new(),
        warnings,
    }
}
