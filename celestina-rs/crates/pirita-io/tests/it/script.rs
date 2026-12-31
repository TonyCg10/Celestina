//! Before and after scripts: how they run and which ones a game could change.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pirita_core::{
    Bottle, BottleFile, Folder, Home, Program, ProgramId, ProgramSettings, ScriptFault, Setting,
};
use pirita_io::paths::Dirs;
use pirita_io::script::{checked, run, writable_by_game, writable_places, AtLimit, Call, Outcome};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn scratch(label: &str) -> Result<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("pirita-script-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(fs::canonicalize(dir)?)
}

fn file(path: &Path, text: &str) -> Result {
    fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    fs::write(path, text)?;
    Ok(())
}

fn go(script: &Path, limit: Duration, at_limit: AtLimit) -> Outcome {
    let env = [
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        ("PIRITA_RUN".to_owned(), "token".to_owned()),
    ];
    let call = Call {
        script,
        program: "Game",
        folder: Path::new("/games/x"),
        env: &env,
    };
    run(call, limit, at_limit, &mut || false)
}

const WAIT: Duration = Duration::from_secs(20);

#[test]
fn a_script_is_told_the_program_and_never_the_token() -> Result {
    let dir = scratch("env")?;
    let script = dir.join("env.sh");
    file(
        &script,
        "echo \"$PIRITA_PROGRAM|$PIRITA_FOLDER|${PIRITA_RUN-unset}|$PWD\" > out\n",
    )?;
    assert_eq!(go(&script, WAIT, AtLimit::Kill), Outcome::Done);
    assert_eq!(
        fs::read_to_string(dir.join("out"))?,
        format!("Game|/games/x|unset|{}\n", dir.display())
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_shebang_runs_and_failures_are_told() -> Result {
    let dir = scratch("fail")?;
    let script = dir.join("go");
    file(&script, "#!/bin/sh\nexit 3\n")?;
    assert_eq!(
        go(&script, WAIT, AtLimit::Kill),
        Outcome::Failed(ScriptFault::Spawn)
    );
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755))?;
    assert_eq!(
        go(&script, WAIT, AtLimit::Kill),
        Outcome::Failed(ScriptFault::Exit(3))
    );
    assert_eq!(
        go(&dir.join("missing.sh"), WAIT, AtLimit::Kill),
        Outcome::Failed(ScriptFault::Spawn)
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_timeout_kills_the_group_and_success_leaves_children() -> Result {
    let dir = scratch("group")?;
    let slow = dir.join("slow.sh");
    file(&slow, "(sleep 1; touch late) &\nsleep 30\n")?;
    assert_eq!(
        go(&slow, Duration::from_millis(200), AtLimit::Kill),
        Outcome::Failed(ScriptFault::TimedOut)
    );
    let leaves = dir.join("leaves.sh");
    file(&leaves, "(sleep 1; echo kept; touch kept) &\n")?;
    assert_eq!(go(&leaves, WAIT, AtLimit::Kill), Outcome::Done);
    assert!(!dir.join("kept").exists(), "it was waited for");
    std::thread::sleep(Duration::from_secs(2));
    assert!(dir.join("kept").exists());
    assert!(!dir.join("late").exists());
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_cancel_stops_the_script() -> Result {
    let dir = scratch("cancel")?;
    let script = dir.join("slow.sh");
    file(&script, "sleep 30\n")?;
    let env = [("PATH".to_owned(), "/usr/bin:/bin".to_owned())];
    let call = Call {
        script: &script,
        program: "Game",
        folder: &dir,
        env: &env,
    };
    assert_eq!(
        run(call, WAIT, AtLimit::Kill, &mut || true),
        Outcome::Cancelled
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn every_name_on_the_way_is_checked() -> Result {
    let dir = scratch("guard")?;
    let game = dir.join("game");
    let mine = dir.join("mine");
    file(&game.join("sub/in.sh"), "")?;
    file(&mine.join("safe.sh"), "")?;
    let places = vec![game.clone()];
    assert_eq!(
        checked(&mine.join("safe.sh"), &places),
        Some(mine.join("safe.sh"))
    );
    symlink(mine.join("safe.sh"), mine.join("link.sh"))?;
    assert_eq!(
        checked(&mine.join("link.sh"), &places),
        Some(mine.join("safe.sh"))
    );
    // A link of mine into the game, a link of the game's out of it, a folder
    // link either way, `..` through the game, and a name not there yet.
    symlink(game.join("sub/in.sh"), mine.join("into.sh"))?;
    symlink(mine.join("safe.sh"), game.join("out.sh"))?;
    symlink(&game, mine.join("folder"))?;
    symlink(&mine, game.join("back"))?;
    symlink(game.join("out.sh"), mine.join("through.sh"))?;
    for bad in [
        game.join("sub/in.sh"),
        mine.join("into.sh"),
        game.join("out.sh"),
        mine.join("folder/sub/in.sh"),
        game.join("back/safe.sh"),
        mine.join("through.sh"),
        mine.join("../game/sub/in.sh"),
        game.join("sub/../../mine/safe.sh"),
        mine.join("folder/sub/../../mine/safe.sh"),
        game.join("later.sh"),
        PathBuf::from("relative.sh"),
    ] {
        assert!(writable_by_game(&bad, &places), "{}", bad.display());
    }
    // The kernel's `..` of the shared folder itself is not the game's to change.
    assert!(!writable_by_game(&game.join("../mine/safe.sh"), &places));
    // A shared folder that holds the script's parent.
    assert!(writable_by_game(
        &mine.join("safe.sh"),
        std::slice::from_ref(&dir)
    ));
    // The place reached through a link.
    assert!(writable_by_game(
        &game.join("sub/in.sh"),
        &[mine.join("folder")]
    ));
    symlink(mine.join("loop"), mine.join("loop"))?;
    assert!(writable_by_game(&mine.join("loop"), &places));
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn the_places_are_what_an_isolated_sandbox_binds_writable() -> Result {
    let dir = scratch("places")?;
    let home = dir.join("home");
    let dirs = Dirs::under(&dir.join("data"), &dir.join("state"));
    let [exe_dir, shared, read_only, free] =
        ["game", "shared", "ro", "free"].map(|name| home.join(name));
    for folder in [&exe_dir, &shared, &read_only, &free] {
        fs::create_dir_all(folder)?;
    }
    let program = |id: &str, exe: PathBuf, settings: ProgramSettings| Program {
        id: ProgramId(id.into()),
        name: id.into(),
        exe,
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: Home::Loose,
        settings,
        broken: false,
        native: false,
        hidden_in: Default::default(),
    };
    let mut bottle = Bottle::new("one");
    bottle.base.folders = vec![
        Folder {
            path: shared.clone(),
            writable: true,
        },
        Folder {
            path: read_only.clone(),
            writable: false,
        },
    ];
    let mut saved = BottleFile::new(bottle);
    saved.programs = vec![
        program("a", exe_dir.join("a.exe"), ProgramSettings::default()),
        program(
            "b",
            free.join("b.exe"),
            ProgramSettings {
                isolate: Setting::Own(false),
                ..ProgramSettings::default()
            },
        ),
    ];
    fs::create_dir_all(dirs.bottles.join("one"))?;
    pirita_core::store::save(&dirs.bottles.join("one/pirita.toml"), &saved)?;
    let places = writable_places(&dirs, &home, None);
    for bad in [
        exe_dir.join("x.sh"),
        shared.join("x.sh"),
        dirs.bottles.join("one/prefix/x.sh"),
    ] {
        assert!(writable_by_game(&bad, &places), "{}", bad.display());
    }
    for good in [read_only.join("x.sh"), free.join("x.sh"), home.join("x.sh")] {
        assert!(!writable_by_game(&good, &places), "{}", good.display());
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}
