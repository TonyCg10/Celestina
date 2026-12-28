//! The bwrap argument list of a sandboxed Wine process, on exact slices.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use pirita_core::sandbox::{wrap, Display, Folder, SandboxSpec, WineBinds};

fn spec() -> SandboxSpec {
    SandboxSpec {
        home: "/home/u".into(),
        uid: 1000,
        runtime_dir: "/run/user/1000".into(),
        wine: Some(WineBinds {
            runner: "/home/u/.local/share/pirita/runners/wine-10".into(),
            components: "/home/u/.local/share/pirita/components".into(),
            server_dir: "/run/user/1000/pirita/wine".into(),
        }),
        prefix: "/home/u/.local/share/pirita/bottles/juegos/prefix".into(),
        exe_dir: Some("/mnt/JUEGOS/Game".into()),
        folders: vec![Folder {
            path: "/mnt/JUEGOS".into(),
            writable: true,
        }],
        network: true,
        shm_dir: "/run/user/1000/pirita/shm".into(),
        display: Display {
            wayland: Some("/run/user/1000/wayland-1".into()),
            x11: Some("/tmp/.X11-unix".into()),
            pipewire: None,
            pulse: None,
        },
        devices: vec!["/dev/dri".into()],
        bus: None,
        extra_ro: Vec::new(),
        host_links: vec![("/bin".into(), "usr/bin".into())],
        cwd: "/mnt/JUEGOS/Game".into(),
        die_with_parent: false,
    }
}

fn inner() -> Vec<OsString> {
    vec!["wine".into(), "start".into(), "game.exe".into()]
}

fn args(spec: &SandboxSpec) -> Vec<String> {
    wrap(Path::new("/usr/bin/bwrap"), spec, &inner())
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

fn find(args: &[String], slice: &[&str]) -> Option<usize> {
    args.windows(slice.len())
        .position(|window| window.iter().zip(slice).all(|(a, b)| a == b))
}

fn has(args: &[String], slice: &[&str]) -> bool {
    find(args, slice).is_some()
}

#[test]
fn unshare_net_only_without_network() {
    let on = args(&spec());
    assert!(!on.iter().any(|a| a == "--unshare-net"));
    assert!(has(
        &on,
        &["--unshare-user-try", "--unshare-pid", "--unshare-uts"]
    ));
    let off = args(&SandboxSpec {
        network: false,
        ..spec()
    });
    assert!(has(
        &off,
        &["--unshare-cgroup-try", "--unshare-net", "--new-session"]
    ));
}

#[test]
fn ipc_is_shared_only_with_an_x_server() {
    let x11 = args(&spec());
    assert!(!x11.iter().any(|a| a == "--unshare-ipc"));
    let mut alone = spec();
    alone.display.x11 = None;
    assert!(args(&alone).iter().any(|a| a == "--unshare-ipc"));
}

#[test]
fn tmpfs_home_precedes_binds_under_it() {
    let a = args(&spec());
    let home = find(&a, &["--tmpfs", "/home/u"]).expect("home tmpfs");
    let prefix = "/home/u/.local/share/pirita/bottles/juegos/prefix";
    let bind = find(&a, &["--bind", prefix, prefix]).expect("prefix bind");
    let runner = "/home/u/.local/share/pirita/runners/wine-10";
    let ro = find(&a, &["--ro-bind", runner, runner]).expect("runner bind");
    assert!(home < bind && home < ro);
    assert!(has(&a, &["--perms", "0700", "--tmpfs", "/run/user/1000"]));
}

#[test]
fn every_sandbox_shares_the_wine_server_folder() {
    let a = args(&spec());
    assert!(has(
        &a,
        &["--bind", "/run/user/1000/pirita/wine", "/tmp/.wine-1000"]
    ));
    assert!(has(
        &a,
        &["--bind", "/run/user/1000/pirita/shm", "/dev/shm"]
    ));
    let tmp = find(&a, &["--tmpfs", "/tmp"]).expect("tmp");
    let server = find(&a, &["--bind", "/run/user/1000/pirita/wine"]).expect("server");
    assert!(tmp < server);
}

#[test]
fn readonly_folder_uses_ro_bind() {
    let a = args(&SandboxSpec {
        folders: vec![Folder {
            path: "/mnt/Media".into(),
            writable: false,
        }],
        ..spec()
    });
    assert!(has(&a, &["--ro-bind", "/mnt/Media", "/mnt/Media"]));
    assert!(!has(&a, &["--bind", "/mnt/Media"]));
}

#[test]
fn parent_folder_is_bound_before_its_child() {
    // The exe folder lies under a read-only folder; it must stay writable.
    let a = args(&SandboxSpec {
        folders: vec![Folder {
            path: "/mnt/JUEGOS".into(),
            writable: false,
        }],
        ..spec()
    });
    let parent = find(&a, &["--ro-bind", "/mnt/JUEGOS", "/mnt/JUEGOS"]).expect("parent");
    let child = find(&a, &["--bind", "/mnt/JUEGOS/Game", "/mnt/JUEGOS/Game"]).expect("child");
    assert!(parent < child);
}

#[test]
fn exe_dir_inside_prefix_is_not_bound_again() {
    let prefix = PathBuf::from("/home/u/.local/share/pirita/bottles/juegos/prefix");
    let exe = prefix.join("drive_c/Game");
    let a = args(&SandboxSpec {
        exe_dir: Some(exe.clone()),
        ..spec()
    });
    assert!(!a.iter().any(|x| Path::new(x) == exe));
}

#[test]
fn env_is_inherited_but_never_the_host_bus() {
    let a = args(&spec());
    assert!(!a.iter().any(|x| x == "--clearenv"));
    assert!(has(&a, &["--unsetenv", "DBUS_SESSION_BUS_ADDRESS"]));
    assert!(!a.iter().any(|x| x == "/run/user/1000/bus"));
}

#[test]
fn x11_folder_is_bound_whole() {
    let a = args(&spec());
    assert!(has(&a, &["--ro-bind", "/tmp/.X11-unix", "/tmp/.X11-unix"]));
}

#[test]
fn bus_socket_bound_and_pointed_at() {
    let a = args(&SandboxSpec {
        bus: Some("/run/user/1000/pirita/bus-tok".into()),
        ..spec()
    });
    assert!(has(
        &a,
        &[
            "--ro-bind",
            "/run/user/1000/pirita/bus-tok",
            "/run/user/1000/bus"
        ]
    ));
    assert!(has(
        &a,
        &[
            "--setenv",
            "DBUS_SESSION_BUS_ADDRESS",
            "unix:path=/run/user/1000/bus"
        ]
    ));
    assert!(!a.iter().any(|x| x == "--unsetenv"));
}

#[test]
fn missing_display_socket_is_left_out() {
    let a = args(&SandboxSpec {
        display: Display {
            wayland: Some("/run/user/1000/wayland-1".into()),
            ..Display::default()
        },
        ..spec()
    });
    assert!(has(
        &a,
        &[
            "--ro-bind",
            "/run/user/1000/wayland-1",
            "/run/user/1000/wayland-1"
        ]
    ));
    assert!(!a.iter().any(|x| x.contains("X11-unix")));
}

#[test]
fn system_is_read_only_and_links_follow_the_host() {
    let a = args(&spec());
    assert!(has(&a, &["--ro-bind", "/usr", "/usr"]));
    assert!(has(&a, &["--ro-bind", "/etc", "/etc"]));
    assert!(has(&a, &["--symlink", "usr/bin", "/bin"]));
    assert!(has(&a, &["--dev-bind-try", "/dev/dri", "/dev/dri"]));
    assert!(!a.iter().any(|x| x == "--die-with-parent"));
    let tool = args(&SandboxSpec {
        die_with_parent: true,
        ..spec()
    });
    assert!(has(&tool, &["--new-session", "--die-with-parent"]));
}

#[test]
fn inner_follows_double_dash() {
    let a = args(&spec());
    assert_eq!(a[0], "/usr/bin/bwrap");
    let n = a.len();
    assert_eq!(
        &a[n - 6..],
        [
            "--chdir",
            "/mnt/JUEGOS/Game",
            "--",
            "wine",
            "start",
            "game.exe"
        ]
    );
}
