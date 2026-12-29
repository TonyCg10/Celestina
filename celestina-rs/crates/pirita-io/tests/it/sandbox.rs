//! Sandbox runner tests with a fake `bwrap`, `gamescope` and
//! `xdg-dbus-proxy` written by the test; nothing here starts a real sandbox.

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use pirita_core::launch::{HostTools, LaunchPlan};
use pirita_core::{BaseSettings, Folder};

use pirita_io::paths::Dirs;
use pirita_io::sandbox::{
    needs_bus, sandbox, start, BusProxy, Host, Place, Run, Sandbox, SandboxError,
};
use pirita_io::script::{writable_by_game, writable_places};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("pirita-sandbox-{label}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn dir(&self, rel: &str) -> Result<PathBuf> {
        let dir = self.0.join(rel);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// An executable shell script `name` running `body`.
    fn tool(&self, name: &str, body: &str) -> Result<PathBuf> {
        let path = self.dir("bin")?.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n"))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        Ok(path)
    }

    /// A tool that writes its arguments, one per line, to `<name>.args`.
    fn recorder(&self, name: &str) -> Result<(PathBuf, PathBuf)> {
        let record = self.0.join(format!("{name}.args"));
        // The environment first: a test waits for the argument file.
        let tool = self.tool(
            name,
            &format!(
                "env > '{}'; for a in \"$@\"; do echo \"$a\"; done > '{}'",
                record.with_extension("env").display(),
                record.display()
            ),
        )?;
        Ok((tool, record))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct World {
    scratch: Scratch,
    host: Host,
    dirs: Dirs,
    prefix: PathBuf,
    runner: PathBuf,
    games: PathBuf,
    record: PathBuf,
}

fn world(label: &str) -> Result<World> {
    let scratch = Scratch::new(label)?;
    let home = scratch.dir("home/u")?;
    let dirs = Dirs::under(&home.join(".local/share"), &home.join(".local/state"));
    let prefix = scratch.dir("home/u/.local/share/pirita/botellas/juegos/prefix")?;
    let runner = scratch.dir("home/u/.local/share/pirita/runners/wine-10")?;
    let games = scratch.dir("mnt/JUEGOS/Game")?;
    let runtime = scratch.dir("run")?;
    let (bwrap, record) = scratch.recorder("bwrap")?;
    let host = Host {
        home,
        uid: 1000,
        runtime_dir: runtime,
        data: dirs.data(),
        config_home: None,
        env: Vec::new(),
        bwrap: Some(bwrap),
        dbus_proxy: None,
    };
    Ok(World {
        scratch,
        host,
        dirs,
        prefix,
        runner,
        games,
        record,
    })
}

impl World {
    fn place(&self) -> Place<'_> {
        Place {
            runner: Some(&self.runner),
            prefix: &self.prefix,
            exe: None,
            cwd: &self.prefix,
        }
    }

    fn sandbox(
        &self,
        effective: &BaseSettings,
        run: Run,
    ) -> std::result::Result<Sandbox, SandboxError> {
        sandbox(&self.host, &self.dirs, effective, self.place(), run)
    }

    fn recorded(&self, record: &Path) -> Result<Vec<String>> {
        wait_for(record)?;
        Ok(fs::read_to_string(record)?
            .lines()
            .map(str::to_owned)
            .collect())
    }

    /// The environment the recorder of `record` ran with, as `NAME=value` lines.
    fn recorded_env(&self, record: &Path) -> Result<Vec<String>> {
        wait_for(record)?;
        Ok(fs::read_to_string(record.with_extension("env"))?
            .lines()
            .map(str::to_owned)
            .collect())
    }
}

fn wait_for(path: &Path) -> Result {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() > Duration::from_secs(5) {
            return Err(format!("{} never appeared", path.display()).into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // The script writes its whole list before it exits.
    std::thread::sleep(Duration::from_millis(50));
    Ok(())
}

fn after_dash(args: &[String]) -> Vec<String> {
    match args.iter().position(|a| a == "--") {
        Some(at) => args[at + 1..].to_vec(),
        None => Vec::new(),
    }
}

fn plan(argv: &[&str], outside: usize, cwd: &Path) -> LaunchPlan {
    LaunchPlan {
        argv: argv.iter().map(OsString::from).collect(),
        outside,
        env: vec![("PIRITA_RUN".into(), "tok".into())],
        cwd: cwd.to_owned(),
        dll_installs: Vec::new(),
        proton_sync: Vec::new(),
        registry: Vec::new(),
        warnings: Vec::new(),
    }
}

#[test]
fn game_runs_inside_bwrap() -> Result {
    let w = world("game")?;
    let exe = w.games.join("game.exe");
    let sandbox = sandbox(
        &w.host,
        &w.dirs,
        &BaseSettings::default(),
        Place {
            exe: Some(&exe),
            cwd: &w.games,
            ..w.place()
        },
        Run::Game,
    )?;
    let mut child = start(
        &sandbox,
        &plan(&["/r/wine", "start", "game.exe"], 0, &w.games),
    )?;
    child.wait()?;
    let args = w.recorded(&w.record)?;
    assert_eq!(after_dash(&args), ["/r/wine", "start", "game.exe"]);
    let games = w.games.canonicalize()?.display().to_string();
    assert!(args.windows(3).any(|x| x == ["--bind", &games, &games]));
    assert!(w
        .recorded_env(&w.record)?
        .contains(&"PIRITA_RUN=tok".to_owned()));
    assert!(!args.iter().any(|a| a == "--die-with-parent"));
    let server = args
        .windows(3)
        .find(|x| x[0] == "--bind" && x[2].starts_with("/tmp/.wine-"))
        .map(|x| PathBuf::from(&x[1]))
        .ok_or("no wine server bind")?;
    assert!(server.starts_with(w.host.runtime_dir.join("pirita")));
    assert!(server
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("wine-")));
    assert_eq!(fs::metadata(&server)?.permissions().mode() & 0o777, 0o700);
    Ok(())
}

/// The X11 folder outlives the X server, so its presence says nothing: a
/// program gets the X socket and the host's IPC only when it is an X client.
#[test]
fn only_an_x_client_shares_the_ipc() -> Result {
    let w = world("ipc")?;
    let sandbox = w.sandbox(&BaseSettings::default(), Run::Game)?;
    let own_ipc = |outside: &[OsString], env: &[(String, String)]| -> Result<bool> {
        let command = sandbox.command(outside, &["wine".into()], env, &w.prefix)?;
        let own = command.get_args().any(|a| a == "--unshare-ipc");
        let socket = command.get_args().any(|a| a == "/tmp/.X11-unix");
        assert_ne!(own, socket);
        Ok(own)
    };
    let no_folder = !Path::new("/tmp/.X11-unix").exists();
    let display = [("DISPLAY".to_owned(), ":0".to_owned())];
    let gamescope = ["gamescope".into(), "--".into()];
    assert!(own_ipc(&[], &[])?);
    assert_eq!(own_ipc(&[], &display)?, no_folder);
    assert_eq!(own_ipc(&gamescope, &[])?, no_folder);
    Ok(())
}

#[test]
fn gamescope_wraps_bwrap() -> Result {
    let w = world("gamescope")?;
    let (gamescope, record) = w.scratch.recorder("gamescope")?;
    let sandbox = w.sandbox(&BaseSettings::default(), Run::Game)?;
    let gamescope = gamescope.display().to_string();
    let launch = plan(
        &[&gamescope, "-f", "--", "/r/wine", "start", "x.exe"],
        3,
        &w.prefix,
    );
    start(&sandbox, &launch)?.wait()?;
    let args = w.recorded(&record)?;
    let bwrap = w.host.bwrap.as_ref().ok_or("bwrap")?.display().to_string();
    assert_eq!(args[..2], ["-f", "--"]);
    assert_eq!(args[2], bwrap);
    assert_eq!(after_dash(&args[2..]), ["/r/wine", "start", "x.exe"]);
    Ok(())
}

#[test]
fn missing_bwrap_starts_nothing() -> Result {
    let mut w = world("missing")?;
    w.host.bwrap = None;
    assert!(matches!(
        w.sandbox(&BaseSettings::default(), Run::Game),
        Err(SandboxError::MissingBwrap)
    ));
    assert!(!w.host.runtime_dir.join("pirita").exists());
    Ok(())
}

#[test]
fn bwrap_start_failure_is_reported() -> Result {
    let mut w = world("failure")?;
    w.host.bwrap = Some(w.scratch.tool(
        "bwrap-failing",
        "echo \"bwrap: Can't mount proc on /newroot/proc: Operation not permitted\" >&2; exit 1",
    )?);
    let sandbox = w.sandbox(&BaseSettings::default(), Run::Game)?;
    let error = start(&sandbox, &plan(&["/r/wine"], 0, &w.prefix))
        .err()
        .ok_or("expected an error")?;
    match error {
        SandboxError::Start(line) => {
            assert!(line.starts_with("bwrap: Can't mount proc"), "{line}");
        }
        other => return Err(format!("{other:?}").into()),
    }
    Ok(())
}

#[test]
fn game_failing_on_its_own_is_not_a_sandbox_error() -> Result {
    let mut w = world("gamefail")?;
    w.host.bwrap = Some(
        w.scratch
            .tool("bwrap-ok", "echo 'err:module: not found' >&2; exit 3")?,
    );
    let sandbox = w.sandbox(&BaseSettings::default(), Run::Game)?;
    assert!(start(&sandbox, &plan(&["/r/wine"], 0, &w.prefix)).is_ok());
    Ok(())
}

#[test]
fn proxy_only_with_gamemode() -> Result {
    let w = world("needs")?;
    let on = w.sandbox(&BaseSettings::default(), Run::Game)?;
    let tools = HostTools {
        gamemoderun: Some("/usr/bin/gamemoderun".into()),
        ..HostTools::default()
    };
    let gamemode = BaseSettings {
        gamemode: true,
        ..BaseSettings::default()
    };
    assert!(needs_bus(&gamemode, &tools, &on));
    assert!(!needs_bus(&BaseSettings::default(), &tools, &on));
    assert!(!needs_bus(&gamemode, &HostTools::default(), &on));
    assert!(!needs_bus(&gamemode, &tools, &Sandbox::off()));
    Ok(())
}

#[test]
fn proxy_socket_removed_on_drop() -> Result {
    let mut w = world("proxy")?;
    let (_, record) = w.scratch.recorder("unused")?;
    let args = record.with_extension("proxy");
    w.host.dbus_proxy = Some(w.scratch.tool(
        "xdg-dbus-proxy",
        &format!(
            "for a in \"$@\"; do echo \"$a\"; done > '{}'; : > \"$2\"; exec sleep 30",
            args.display()
        ),
    )?);
    let proxy = BusProxy::start(&w.host, "unix:path=/run/user/1000/bus", "tok")?;
    let socket = proxy.socket().to_owned();
    assert!(socket.exists());
    assert_eq!(socket, w.host.runtime_dir.join("pirita/bus-tok"));
    let recorded = w.recorded(&args)?;
    assert_eq!(
        recorded,
        [
            "unix:path=/run/user/1000/bus",
            &socket.display().to_string(),
            "--filter",
            "--talk=com.feralinteractive.GameMode"
        ]
    );
    drop(proxy);
    assert!(!socket.exists());
    Ok(())
}

#[test]
fn isolation_off_runs_unwrapped() -> Result {
    let w = world("off")?;
    let off = BaseSettings {
        isolate: false,
        ..BaseSettings::default()
    };
    let sandbox = w.sandbox(&off, Run::Game)?;
    assert!(!sandbox.is_on());
    let (wine, record) = w.scratch.recorder("wine")?;
    let wine = wine.display().to_string();
    start(&sandbox, &plan(&[&wine, "start", "x.exe"], 0, &w.prefix))?.wait()?;
    assert_eq!(w.recorded(&record)?, ["start", "x.exe"]);
    assert!(!w.record.exists());
    Ok(())
}

#[test]
fn refused_folder_is_not_bound() -> Result {
    let w = world("refused")?;
    let ssh = w.scratch.dir("home/u/.ssh")?;
    let effective = BaseSettings {
        folders: vec![
            Folder {
                path: w.host.home.clone(),
                writable: true,
            },
            Folder {
                path: ssh.clone(),
                writable: false,
            },
            Folder {
                path: w.games.clone(),
                writable: false,
            },
        ],
        ..BaseSettings::default()
    };
    let sandbox = w.sandbox(&effective, Run::Tool)?;
    sandbox
        .command(&[], &["/r/wine".into()], &[], &w.prefix)?
        .status()?;
    let args = w.recorded(&w.record)?;
    let home = w.host.home.canonicalize()?.display().to_string();
    let games = w.games.canonicalize()?.display().to_string();
    assert!(!args
        .windows(2)
        .any(|x| x[0].ends_with("bind") && x[1] == home));
    assert!(!args.iter().any(|a| a.ends_with(".ssh")));
    assert!(args.windows(3).any(|x| x == ["--ro-bind", &games, &games]));
    Ok(())
}

#[test]
fn prefix_steps_run_inside() -> Result {
    let mut w = world("prefix")?;
    let record = w.scratch.0.join("steps");
    w.host.bwrap = Some(w.scratch.tool(
        "bwrap-prefix",
        &format!(
            "echo \"$*\" >> '{}'\n\
             mkdir -p \"$WINEPREFIX/drive_c/windows/system32\"\n\
             touch \"$WINEPREFIX/system.reg\" \"$WINEPREFIX/user.reg\" \
             \"$WINEPREFIX/drive_c/windows/system32/kernel32.dll\"",
            record.display()
        ),
    )?);
    let dir = w.prefix.with_file_name("nuevo");
    let sandbox = sandbox(
        &w.host,
        &w.dirs,
        &BaseSettings::default(),
        Place {
            prefix: &dir,
            cwd: &dir,
            ..w.place()
        },
        Run::Tool,
    )?;
    let runner = pirita_core::launch::RunnerLayout {
        dist: w.runner.clone(),
        is_proton: false,
        wine: w.runner.join("bin/wine"),
        wineserver: w.runner.join("bin/wineserver"),
        lib_dirs: Vec::new(),
    };
    pirita_io::prefix::create(&sandbox, &runner, &[], &dir)?;
    let steps = fs::read_to_string(&record)?;
    let wine = runner.wine.display().to_string();
    let lines: Vec<&str> = steps.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(
        lines[0].ends_with(&format!("-- {wine} wineboot -i")),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].ends_with(&format!("-- {wine} wineboot -u")),
        "{}",
        lines[1]
    );
    assert!(lines.iter().all(|line| line.contains("--die-with-parent")));
    Ok(())
}

#[test]
fn winetricks_runs_inside_with_its_cache() -> Result {
    let w = world("winetricks")?;
    let off_line = BaseSettings {
        network: false,
        ..BaseSettings::default()
    };
    let sandbox = w.sandbox(&off_line, Run::Tool)?;
    let script = w.scratch.tool("winetricks", "exit 0")?;
    let cache = w.dirs.data().join("cache/winetricks");
    let env = vec![("WINEPREFIX".to_owned(), w.prefix.display().to_string())];
    pirita_io::winetricks::run(
        sandbox,
        Path::new("/usr/bin/bash"),
        &script,
        &cache,
        "vcrun2022",
        &env,
        &celestina_core::CancellationToken::new(),
    )?;
    let args = w.recorded(&w.record)?;
    let script = script.display().to_string();
    assert_eq!(
        after_dash(&args),
        ["/usr/bin/bash", &script, "-q", "vcrun2022"]
    );
    let cache = cache.display().to_string();
    assert!(args.windows(3).any(|x| x == ["--bind", &cache, &cache]));
    assert!(args
        .windows(3)
        .any(|x| x == ["--ro-bind-try", &script, &script]));
    let w_cache = format!("W_CACHE={cache}");
    assert!(w.recorded_env(&w.record)?.contains(&w_cache));
    // Downloads need the network even when the game has none.
    assert!(!args.iter().any(|a| a == "--unshare-net"));
    Ok(())
}

#[test]
fn a_tool_runs_inside_the_bottles_sandbox() -> Result {
    let w = world("tool")?;
    let sandbox = w.sandbox(&BaseSettings::default(), Run::Tool)?;
    let layout = pirita_core::launch::RunnerLayout {
        dist: w.runner.clone(),
        is_proton: false,
        wine: w.runner.join("bin/wine"),
        wineserver: w.runner.join("bin/wineserver"),
        lib_dirs: Vec::new(),
    };
    let command = pirita_io::prefix_tool::command(
        &sandbox,
        &layout,
        &w.prefix,
        pirita_io::prefix_tool::Tool::Winecfg,
        &[],
    )?;
    assert_eq!(
        Some(command.get_program()),
        w.host.bwrap.as_deref().map(Path::as_os_str)
    );
    let args: Vec<String> = command
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let wine = w.runner.join("bin/wine").display().to_string();
    assert_eq!(after_dash(&args), [wine, "winecfg".to_owned()]);
    Ok(())
}

#[test]
fn a_native_program_sees_its_home_and_folder_and_no_wine() -> Result {
    let w = world("native")?;
    let exe = w.games.join("run.sh");
    let private = w
        .scratch
        .dir("home/u/.local/share/pirita/sueltos/run/home")?;
    let sandbox = sandbox(
        &w.host,
        &w.dirs,
        &BaseSettings::default(),
        Place {
            runner: None,
            prefix: &private,
            exe: Some(&exe),
            cwd: &w.games,
        },
        Run::Game,
    )?;
    let mut child = start(&sandbox, &plan(&["/g/run.sh"], 0, &w.games))?;
    child.wait()?;
    let args = w.recorded(&w.record)?;
    let text = |path: &Path| path.canonicalize().map(|p| p.display().to_string());
    let (private, games, home) = (text(&private)?, text(&w.games)?, text(&w.host.home)?);
    assert!(args.windows(3).any(|x| x == ["--bind", &private, &private]));
    assert!(args.windows(3).any(|x| x == ["--bind", &games, &games]));
    assert!(args.windows(2).any(|x| x == ["--tmpfs", &home]));
    assert!(!args
        .windows(3)
        .any(|x| x[0].ends_with("bind") && x[1] == home));
    assert!(!args.iter().any(|a| a.starts_with("/tmp/.wine-")));
    assert!(!args.contains(&w.runner.display().to_string()));
    Ok(())
}

#[test]
fn a_folder_once_bound_writable_stays_refused_to_scripts() -> Result {
    let w = world("record")?;
    let shared = w.scratch.dir("mnt/shared")?;
    let settings = BaseSettings {
        folders: vec![Folder {
            path: shared.clone(),
            writable: true,
        }],
        ..BaseSettings::default()
    };
    let script = shared.join("before.sh");
    let empty = Dirs::under(&w.host.home.join("other"), &w.host.home.join("other"));
    let refused =
        |dirs: &Dirs| writable_by_game(&script, &writable_places(dirs, &w.host.home, None));
    assert!(!refused(&w.dirs));
    w.sandbox(&settings, Run::Game)?;
    // No program or environment names the folder: only the record does.
    assert!(refused(&w.dirs));
    assert!(!refused(&empty));
    // An unreadable record refuses everything.
    fs::create_dir_all(empty.sessions.with_file_name("writable-folders"))?;
    assert!(refused(&empty));
    Ok(())
}
