//! One test per row of the plan's "Launch mapping" table, on exact strings.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::*;
use crate::ids::{BottleSlug, ProgramId};
use crate::program::Home;
use crate::settings::{Gamescope, ProgramSettings, Setting};

fn runner(is_proton: bool) -> RunnerLayout {
    RunnerLayout {
        dist: PathBuf::from("/r/files"),
        is_proton,
        wine: PathBuf::from("/r/files/bin/wine64"),
        wineserver: PathBuf::from("/r/files/bin/wineserver"),
        lib_dirs: vec![
            PathBuf::from("/r/files/lib"),
            PathBuf::from("/r/files/lib64"),
        ],
    }
}

fn ctx() -> LaunchCtx {
    LaunchCtx {
        prefix: PathBuf::from("/p"),
        bottle_dir: PathBuf::from("/b"),
        runner: runner(false),
        host_env: vec![
            ("HOME".into(), "/home/u".into()),
            ("DISPLAY".into(), ":0".into()),
            ("WAYLAND_DISPLAY".into(), "wayland-1".into()),
            ("SECRET_TOKEN".into(), "x".into()),
            ("LD_PRELOAD".into(), "/evil.so".into()),
        ],
        wayland_display: true,
        ntsync: false,
        gpu: Gpu::Amd,
        token: "tok-1".into(),
        tools: HostTools {
            gamescope: Some("gamescope".into()),
            gamemoderun: Some("gamemoderun".into()),
            mangohud: Some("mangohud".into()),
        },
        components: Components {
            root: PathBuf::from("/c"),
            nvapi: None,
            latencyflex: None,
        },
    }
}

fn program() -> Program {
    Program {
        id: ProgramId("id-1".into()),
        name: "Game".into(),
        exe: PathBuf::from("/games/G/game.exe"),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: Home::Bottle(BottleSlug::from_name("Juegos")),
        settings: ProgramSettings::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }
}

fn env_of<'a>(plan: &'a LaunchPlan, name: &str) -> Option<&'a str> {
    plan.env
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn argv(plan: &LaunchPlan) -> Vec<String> {
    plan.argv
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

fn dxvk_base() -> BaseSettings {
    BaseSettings {
        dxvk: Some(Version("dxvk-3.1.1".into())),
        ..BaseSettings::default()
    }
}

#[test]
fn base_env_whitelist_only() {
    let plan = plan(&BaseSettings::default(), &program(), &ctx());
    assert_eq!(env_of(&plan, "HOME"), Some("/home/u"));
    assert_eq!(env_of(&plan, "SECRET_TOKEN"), None);
    assert_eq!(env_of(&plan, "LD_PRELOAD"), None);
    assert_eq!(env_of(&plan, "WINEPREFIX"), Some("/p"));
    assert_eq!(env_of(&plan, "WINEARCH"), Some("win64"));
    assert_eq!(env_of(&plan, "WINE"), Some("/r/files/bin/wine64"));
    assert_eq!(env_of(&plan, "WINEDEBUG"), Some("fixme-all"));
    assert_eq!(
        env_of(&plan, "LD_LIBRARY_PATH"),
        Some("/r/files/lib:/r/files/lib64")
    );
    assert_eq!(env_of(&plan, "WINEDLLOVERRIDES"), Some("winemenubuilder="));
    assert_eq!(env_of(&plan, "DISABLE_LFX"), Some("1"));
    assert_eq!(
        argv(&plan),
        [
            "/r/files/bin/wine64",
            "start",
            "/wait",
            "/unix",
            "/games/G/game.exe"
        ]
    );
    assert_eq!(plan.cwd, PathBuf::from("/games/G"));
}

#[test]
fn dxvk_env_and_installs() {
    let plan = plan(&dxvk_base(), &program(), &ctx());
    assert_eq!(env_of(&plan, "WINE_LARGE_ADDRESS_AWARE"), Some("1"));
    assert_eq!(
        env_of(&plan, "DXVK_SHADER_CACHE_PATH"),
        Some("/b/cache/dxvk_shader")
    );
    assert_eq!(env_of(&plan, "STAGING_SHARED_MEMORY"), Some("1"));
    assert_eq!(env_of(&plan, "__GL_SHADER_DISK_CACHE"), Some("1"));
    assert_eq!(
        env_of(&plan, "__GL_SHADER_DISK_CACHE_PATH"),
        Some("/b/cache/gl_shader")
    );
    assert_eq!(
        env_of(&plan, "MESA_SHADER_CACHE_DIR"),
        Some("/b/cache/mesa_shader")
    );
    assert_eq!(plan.dll_installs.len(), 10);
    assert_eq!(
        plan.dll_installs[0],
        DllInstall {
            from: "/c/dxvk/dxvk-3.1.1/x64/d3d8.dll".into(),
            to: "/p/drive_c/windows/system32/d3d8.dll".into(),
            backup: "/p/drive_c/windows/system32/d3d8.dll.bck".into(),
        }
    );
    assert_eq!(
        plan.dll_installs[1].to,
        PathBuf::from("/p/drive_c/windows/syswow64/d3d8.dll")
    );
    assert_eq!(
        plan.dll_installs[1].from,
        PathBuf::from("/c/dxvk/dxvk-3.1.1/x32/d3d8.dll")
    );
    assert!(plan.registry.contains(&RegEdit::set(
        registry::DLL_OVERRIDES,
        "d3d11",
        "native,builtin"
    )));
    assert!(plan
        .registry
        .contains(&RegEdit::delete(registry::DLL_OVERRIDES, "d3d12")));
}

#[test]
fn program_dxvk_off_adds_builtin_override() {
    let mut p = program();
    p.settings.dxvk = Setting::Own(None);
    let plan = plan(&dxvk_base(), &p, &ctx());
    assert_eq!(
        env_of(&plan, "WINEDLLOVERRIDES"),
        Some("d3d8,d3d9,d3d10core,d3d11,dxgi=b;winemenubuilder=")
    );
    // The prefix keeps its bottle's DXVK for the programs sharing it.
    assert_eq!(plan.dll_installs.len(), 10);
    assert_eq!(env_of(&plan, "DXVK_SHADER_CACHE_PATH"), None);
}

#[test]
fn frame_limit_sets_dxvk_config_and_vkd3d() {
    let base = BaseSettings {
        frame_rate_limit: 60,
        env: [("DXVK_CONFIG".to_owned(), "dxgi.syncInterval = 0".to_owned())].into(),
        ..BaseSettings::default()
    };
    let plan = plan(&base, &program(), &ctx());
    assert_eq!(
        env_of(&plan, "DXVK_CONFIG"),
        Some("dxgi.syncInterval = 0; dxgi.maxFrameRate = 60; d3d9.maxFrameRate = 60")
    );
    assert_eq!(env_of(&plan, "VKD3D_FRAME_RATE"), Some("60"));
}

#[test]
fn sync_ntsync_falls_back_to_fsync() {
    let base = BaseSettings {
        sync: Sync::Ntsync,
        ..BaseSettings::default()
    };
    let plan_without = plan(&base, &program(), &ctx());
    assert_eq!(env_of(&plan_without, "WINEFSYNC"), Some("1"));
    assert_eq!(env_of(&plan_without, "PROTON_NO_NTSYNC"), Some("1"));
    assert_eq!(env_of(&plan_without, "WINENTSYNC"), None);
    let mut with = ctx();
    with.ntsync = true;
    let plan_with = plan(&base, &program(), &with);
    assert_eq!(env_of(&plan_with, "WINENTSYNC"), Some("1"));
    assert_eq!(env_of(&plan_with, "WINEFSYNC"), None);
    let esync = BaseSettings {
        sync: Sync::Esync,
        ..BaseSettings::default()
    };
    assert_eq!(
        env_of(&plan(&esync, &program(), &ctx()), "WINEESYNC"),
        Some("1")
    );
}

#[test]
fn wayland_proton_overrides() {
    let base = BaseSettings {
        wayland: true,
        ..BaseSettings::default()
    };
    let mut proton = ctx();
    proton.runner = runner(true);
    let plan = plan(&base, &program(), &proton);
    assert_eq!(env_of(&plan, "DISPLAY"), None);
    assert_eq!(env_of(&plan, "WINE_USE_EGL"), Some("1"));
    assert_eq!(
        env_of(&plan, "WINEDLLOVERRIDES"),
        Some("winemenubuilder=;winex11.drv=d;winewayland.drv=b")
    );
    assert_eq!(env_of(&plan, "WINE_DISABLE_FULLSCREEN_HACK"), Some("1"));
    assert_eq!(env_of(&plan, "WINE_MOVE_HACK"), Some("1"));
    assert_eq!(env_of(&plan, "PROTON_USE_XALIA"), Some("0"));
    assert_eq!(env_of(&plan, "PROTON_NO_STEAMINPUT"), Some("1"));
    assert!(plan
        .registry
        .contains(&RegEdit::set(registry::DRIVERS, "Graphics", "x11,wayland")));
    // A Proton tree also gets its prefix preparation.
    assert!(plan.proton_sync.contains(&FileSync::Copy {
        from: "/r/files/share/default_pfx/drive_c/windows/system32/libvkd3d-1.dll".into(),
        to: "/p/drive_c/windows/system32/libvkd3d-1.dll".into(),
    }));
    // Off: the driver value is deleted and X11 stays.
    let off = plan_off();
    assert_eq!(env_of(&off, "DISPLAY"), Some(":0"));
    assert!(off
        .registry
        .contains(&RegEdit::delete(registry::DRIVERS, "Graphics")));
}

fn plan_off() -> LaunchPlan {
    plan(&BaseSettings::default(), &program(), &ctx())
}

fn gamescope_base() -> BaseSettings {
    BaseSettings {
        gamescope: Gamescope {
            on: true,
            game: (1920, 1080),
            window: (3840, 2160),
            fps: 120,
            fps_unfocused: 10,
            integer_scaling: false,
            borderless: true,
            fullscreen: true,
            extra: "--force-grab-cursor".into(),
        },
        ..BaseSettings::default()
    }
}

#[test]
fn gamescope_args_order() {
    let plan = plan(&gamescope_base(), &program(), &ctx());
    assert_eq!(plan.outside, 17);
    assert_eq!(plan_off().outside, 0);
    assert_eq!(
        argv(&plan),
        [
            "gamescope",
            "-w",
            "1920",
            "-h",
            "1080",
            "-W",
            "3840",
            "-H",
            "2160",
            "-r",
            "120",
            "-o",
            "10",
            "-b",
            "--force-grab-cursor",
            "-f",
            "--",
            "/r/files/bin/wine64",
            "start",
            "/wait",
            "/unix",
            "/games/G/game.exe",
        ]
    );
}

#[test]
fn mangohud_under_gamescope_uses_mangoapp() {
    let mut base = gamescope_base();
    base.mangohud = true;
    let plan = plan(&base, &program(), &ctx());
    let args = argv(&plan);
    assert!(args.contains(&"--mangoapp".to_owned()));
    assert!(!args.contains(&"mangohud".to_owned()));
    assert_eq!(env_of(&plan, "MANGOHUD"), None);
    assert_eq!(
        env_of(&plan, "MANGOHUD_CONFIG"),
        Some("read_cfg,no_display")
    );
}

#[test]
fn wrapper_order() {
    let mut base = gamescope_base();
    base.gamemode = true;
    let plan_scoped = plan(&base, &program(), &ctx());
    let args = argv(&plan_scoped);
    let dashes = args.iter().position(|a| a == "--");
    let gamemode = args.iter().position(|a| a == "gamemoderun");
    let wine = args.iter().position(|a| a == "/r/files/bin/wine64");
    assert!(dashes < gamemode && gamemode < wine, "{args:?}");

    let plain = BaseSettings {
        gamemode: true,
        mangohud: true,
        mangohud_on_start: true,
        ..BaseSettings::default()
    };
    let plan_plain = plan(&plain, &program(), &ctx());
    assert_eq!(
        argv(&plan_plain)[..3],
        ["gamemoderun", "mangohud", "/r/files/bin/wine64"]
    );
    assert_eq!(env_of(&plan_plain, "MANGOHUD"), Some("1"));
    assert_eq!(env_of(&plan_plain, "MANGOHUD_DLSYM"), Some("1"));
    assert_eq!(env_of(&plan_plain, "MANGOHUD_CONFIG"), None);

    // A wrapper missing from the host is skipped, never fatal.
    let mut bare = ctx();
    bare.tools = HostTools::default();
    let skipped = plan(&plain, &program(), &bare);
    assert_eq!(argv(&skipped)[0], "/r/files/bin/wine64");
    assert!(skipped
        .warnings
        .contains(&Warning::MissingTool("gamemoderun")));
}

#[test]
fn virtual_desktop_runs_explorer() {
    let base = BaseSettings {
        virtual_desktop: Some((1280, 720)),
        ..BaseSettings::default()
    };
    let mut p = program();
    p.args = "-windowed \"two words\"".into();
    let plan = plan(&base, &p, &ctx());
    assert_eq!(
        argv(&plan),
        [
            "/r/files/bin/wine64",
            "explorer",
            "/desktop=id-1,1280x720",
            "/games/G/game.exe",
            "-windowed",
            "two words",
        ]
    );
    assert!(plan.registry.contains(&RegEdit::set(
        registry::EXPLORER_DESKTOPS,
        "Default",
        "1280x720"
    )));
}

#[test]
fn msi_uses_msiexec() {
    let mut p = program();
    p.exe = "/games/setup.MSI".into();
    assert_eq!(
        argv(&plan(&BaseSettings::default(), &p, &ctx()))[1..3],
        ["msiexec", "/i"]
    );
    p.exe = "/games/run.bat".into();
    assert_eq!(
        argv(&plan(&BaseSettings::default(), &p, &ctx()))[1..3],
        ["cmd", "/c"]
    );
    p.exe = "/games/Game.lnk".into();
    assert_eq!(
        argv(&plan(&BaseSettings::default(), &p, &ctx()))[1..3],
        ["start", "/unix"]
    );
}

#[test]
fn user_env_wins_over_defaults() {
    let mut base = dxvk_base();
    base.env
        .insert("DXVK_SHADER_CACHE_PATH".into(), "/mine".into());
    base.env.insert("WINEDEBUG".into(), "-all".into());
    let mut p = program();
    p.settings.env.insert("WINEDEBUG".into(), "+seh".into());
    p.settings
        .dll_overrides
        .insert("xinput1_3".into(), "n,b".into());
    let plan = plan(&base, &p, &ctx());
    assert_eq!(env_of(&plan, "DXVK_SHADER_CACHE_PATH"), Some("/mine"));
    assert_eq!(env_of(&plan, "WINEDEBUG"), Some("+seh"));
    assert_eq!(
        env_of(&plan, "WINEDLLOVERRIDES"),
        Some("xinput1_3=n,b;winemenubuilder=")
    );
}

#[test]
fn token_always_set() {
    let mut p = program();
    p.settings.env.insert(TOKEN_VAR.into(), "forged".into());
    let plan = plan(&BaseSettings::default(), &p, &ctx());
    assert_eq!(env_of(&plan, TOKEN_VAR), Some("tok-1"));
}

#[test]
fn program_own_dxvk_with_bottle_off_is_native_for_its_run() {
    let mut p = program();
    p.settings.dxvk = Setting::Own(Some(Version("dxvk-3.1.1".into())));
    let plan = plan(&BaseSettings::default(), &p, &ctx());
    assert_eq!(
        env_of(&plan, "WINEDLLOVERRIDES"),
        Some("d3d8,d3d9,d3d10core,d3d11,dxgi=n,b;winemenubuilder=")
    );
    assert!(plan
        .registry
        .contains(&RegEdit::delete(registry::DLL_OVERRIDES, "d3d11")));
}

#[test]
fn registry_imports_only_on_change() {
    let edits = vec![
        RegEdit::set(registry::DRIVERS, "Graphics", "x11,wayland"),
        RegEdit::delete(registry::EXPLORER, "Desktop"),
    ];
    assert!(needs_import(&Default::default(), &edits));
    assert!(!needs_import(&record(&edits), &edits));
    assert_eq!(
        reg_file(&edits),
        "Windows Registry Editor Version 5.00\n\n\
[HKEY_CURRENT_USER\\Software\\Wine\\Drivers]\n\"Graphics\"=\"x11,wayland\"\n\n\
[HKEY_CURRENT_USER\\Software\\Wine\\Explorer]\n\"Desktop\"=-\n"
    );
}

#[test]
fn new_prefix_runs_wineboot_twice() {
    let steps = new_prefix_steps(&runner(false), &PathBuf::from("/p"));
    assert_eq!(steps.len(), 4);
    assert_eq!(
        steps[0],
        Step::Run {
            argv: vec![
                OsString::from("/r/files/bin/wine64"),
                "wineboot".into(),
                "-i".into()
            ],
            env: vec![(
                "WINEDLLOVERRIDES".into(),
                "winemenubuilder=d;mscoree=d".into()
            )],
        }
    );
}

#[test]
fn words_split_like_a_shell() {
    assert_eq!(
        split_words(r#"a 'b c' "d \"e\"" f\ g"#),
        Some(vec![
            "a".into(),
            "b c".into(),
            "d \"e\"".into(),
            "f g".into()
        ])
    );
    assert_eq!(split_words("'open"), None);
}

fn native_ctx() -> NativeCtx {
    NativeCtx {
        home: "/data/loose/demo/home".into(),
        host_env: vec![
            ("HOME".into(), "/home/u".into()),
            ("XDG_CONFIG_HOME".into(), "/home/u/.config".into()),
            ("SECRET_TOKEN".into(), "s".into()),
            ("DRI_PRIME".into(), "0".into()),
            ("PATH".into(), "/usr/bin".into()),
        ],
        gpu: Gpu::Amd,
        token: "tok".into(),
        openers: Some("/data/loose/demo/openers".into()),
        tools: HostTools::default(),
    }
}

fn native_program(exe: &str) -> Program {
    let mut program = program();
    program.exe = exe.into();
    program.cwd = None;
    program.args = "--windowed 'a b'".into();
    program.native = true;
    program.home = Home::Loose;
    program
}

fn value<'a>(plan: &'a LaunchPlan, name: &str) -> Option<&'a str> {
    plan.env
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

#[test]
fn a_native_program_runs_as_it_is_with_the_host_environment() {
    let base = BaseSettings {
        isolate: false,
        discrete_gpu: true,
        mangohud: true,
        ..BaseSettings::default()
    };
    let plan = plan_native(
        &base,
        &native_program("/games/demo/run.sh"),
        &native_ctx(),
        b"#!/b",
    );
    assert_eq!(plan.argv, ["/games/demo/run.sh", "--windowed", "a b"]);
    assert_eq!(plan.cwd, Path::new("/games/demo"));
    assert_eq!(value(&plan, "HOME"), Some("/home/u"));
    assert_eq!(value(&plan, "SECRET_TOKEN"), Some("s"));
    assert_eq!(value(&plan, "DRI_PRIME"), Some("1"));
    assert_eq!(value(&plan, "MANGOHUD"), Some("1"));
    assert_eq!(value(&plan, "MANGOHUD_CONFIG"), None);
    assert_eq!(
        value(&plan, "PATH"),
        Some("/data/loose/demo/openers:/usr/bin")
    );
    assert_eq!(value(&plan, "PIRITA_RUN"), Some("tok"));
    assert_eq!(value(&plan, "WINEPREFIX"), None);
    assert_eq!(value(&plan, "APPIMAGE_EXTRACT_AND_RUN"), None);
    assert!(plan.dll_installs.is_empty() && plan.registry.is_empty());
}

#[test]
fn a_script_without_a_shebang_runs_with_bash_and_an_elf_does_not() {
    let base = BaseSettings {
        isolate: false,
        ..BaseSettings::default()
    };
    let script = plan_native(&base, &native_program("/g/a.sh"), &native_ctx(), b"echo");
    assert_eq!(script.argv[..2], ["bash", "/g/a.sh"]);
    let elf = plan_native(&base, &native_program("/g/a"), &native_ctx(), b"\x7fELF");
    assert_eq!(elf.argv[0], "/g/a");
}

#[test]
fn an_isolated_native_program_gets_a_private_home_and_a_reduced_environment() {
    let base = BaseSettings {
        isolate: true,
        ..BaseSettings::default()
    };
    let plan = plan_native(
        &base,
        &native_program("/g/a.AppImage"),
        &native_ctx(),
        b"\x7fELF",
    );
    assert_eq!(value(&plan, "HOME"), Some("/data/loose/demo/home"));
    assert_eq!(value(&plan, "XDG_CONFIG_HOME"), None);
    assert_eq!(value(&plan, "SECRET_TOKEN"), None);
    assert!(!value(&plan, "PATH").unwrap_or_default().contains("openers"));
    assert_eq!(value(&plan, "APPIMAGE_EXTRACT_AND_RUN"), Some("1"));
}
