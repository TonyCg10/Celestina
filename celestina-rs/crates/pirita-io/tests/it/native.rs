//! Native programs over temporary folders: what kind a file is, its execute
//! permission and the loose folder made for it.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use pirita_core::{Home, Program, ProgramId, ProgramSettings};
use pirita_io::native::{
    create_native, file_kind, is_executable, make_executable, read_head, write_opener, FileKind,
    NATIVE_HOME,
};
use pirita_io::paths::Dirs;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn scratch(label: &str) -> Result<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("pirita-native-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn a_file_is_told_by_its_extension_then_its_start() -> Result {
    let dir = scratch("kinds")?;
    for (name, bytes, kind) in [
        ("game", &b"\x7fELF\x02\x01"[..], FileKind::Elf),
        ("Game.AppImage", b"\x7fELF\x02\x01", FileKind::Elf),
        ("start", b"#!/bin/sh\n", FileKind::Shebang),
        ("run.SH", b"echo hi\n", FileKind::Script),
        ("notes.txt", b"hello", FileKind::Unknown),
        ("game.exe", b"MZ", FileKind::Windows),
        ("setup.msi", b"", FileKind::Windows),
    ] {
        let path = dir.join(name);
        fs::write(&path, bytes)?;
        assert_eq!(file_kind(&path)?, kind, "{name}");
    }
    assert!(file_kind(&dir.join("missing")).is_err());
    assert!(file_kind(&dir.join("missing.exe")).is_err());
    fs::create_dir(dir.join("x.exe"))?;
    assert!(file_kind(&dir.join("x.exe")).is_err());
    assert!(read_head(&dir).is_err());
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn giving_permission_adds_only_the_owners_execute_bit() -> Result {
    let dir = scratch("mode")?;
    let file = dir.join("run.sh");
    fs::write(&file, "echo")?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640))?;
    assert!(!is_executable(&file));
    make_executable(&file)?;
    assert!(is_executable(&file));
    assert_eq!(fs::metadata(&file)?.permissions().mode() & 0o777, 0o740);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_native_program_gets_a_home_and_no_prefix() -> Result {
    let root = scratch("create")?;
    let dirs = Dirs::under(&root.join("data"), &root.join("state"));
    let program = Program {
        id: ProgramId("0b0e".into()),
        name: "Run".into(),
        exe: root.join("run.sh"),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: Home::Loose,
        settings: ProgramSettings::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    };
    let entry = create_native(&dirs, &program)?;
    assert!(entry.is_native() && entry.dir.starts_with(&dirs.loose));
    assert!(entry.dir.join(NATIVE_HOME).is_dir());
    assert!(!entry.prefix().exists());
    let file = pirita_core::load(&entry.manifest())?;
    assert!(file.loose && !file.bottle.base.isolate && !file.isolation_unset);
    assert!(file.programs[0].native);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn the_opener_drops_the_launch_token() -> Result {
    let dir = scratch("opener")?;
    let bin = dir.join("it's bin");
    fs::create_dir_all(&bin)?;
    let real = bin.join("xdg-open");
    fs::write(
        &real,
        "#!/bin/sh\nprintf '%s|%s' \"${PIRITA_RUN-none}\" \"$1\"\n",
    )?;
    fs::set_permissions(&real, fs::Permissions::from_mode(0o755))?;
    let openers = dir.join("openers");
    assert_eq!(
        write_opener(&openers, bin.as_os_str())?,
        Some(openers.clone())
    );
    let output = std::process::Command::new(openers.join("xdg-open"))
        .arg("http://a b")
        .env("PIRITA_RUN", "tok")
        .output()?;
    assert_eq!(output.stdout, b"none|http://a b");
    // Its own folder first in `PATH`: the real one is still the one called.
    let path = std::env::join_paths([&openers, &bin])?;
    write_opener(&openers, &path)?;
    assert!(fs::read_to_string(openers.join("xdg-open"))?.contains("bin/xdg-open"));
    assert_eq!(write_opener(&openers, dir.as_os_str())?, None);
    Ok(())
}
