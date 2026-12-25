//! IO adapter tests over temporary folders and fake tools written by the
//! test itself; nothing here runs a real Wine, curl or winetricks.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use celestina_core::CancellationToken;
use pirita_core::catalogue::ChecksumKind;
use pirita_core::launch::{DllInstall, LaunchPlan};

use pirita_io::child::ChildError;
use pirita_io::copy::{self, CopyError};
use pirita_io::download::{self, DownloadError};
use pirita_io::extract::{self, ExtractError};
use pirita_io::{prefix, tools, wine, winetricks};

struct Scratch(PathBuf);

impl Scratch {
    fn new(base: &Path, label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("pirita-io-{label}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn tmp(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Self::new(&std::env::temp_dir(), label)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn script(dir: &Path, name: &str, body: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n"))?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    Ok(path)
}

fn tree(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(root.join("drive_c/windows"))?;
    fs::write(root.join("drive_c/windows/a.dll"), b"dll")?;
    fs::write(root.join("bottle.yml"), b"x")?;
    fs::write(root.join("bottle.yml.bak"), b"x")?;
    Ok(())
}

#[test]
fn reflink_falls_back_with_named_error_on_tmpfs() -> Result<(), Box<dyn std::error::Error>> {
    let shm = Path::new("/dev/shm");
    if !shm.is_dir() {
        return Ok(());
    }
    let scratch = Scratch::new(shm, "reflink")?;
    let (src, dst) = (scratch.0.join("src"), scratch.0.join("dst"));
    tree(&src)?;
    let error = copy::reflink_tree(&src, &dst, &[])
        .err()
        .ok_or("expected an error")?;
    assert!(
        matches!(error, CopyError::NotReflinkable { .. }),
        "{error:?}"
    );
    assert!(!dst.exists());
    assert!(!scratch.0.join("dst.partial").exists());
    Ok(())
}

#[test]
fn real_copy_skips_excluded_and_reports() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("real")?;
    let (src, dst) = (scratch.0.join("src"), scratch.0.join("dst"));
    tree(&src)?;
    let mut seen = 0;
    let report = copy::real_tree(
        &src,
        &dst,
        &["bottle.yml*"],
        &mut |bytes| seen = bytes,
        &CancellationToken::new(),
    )?;
    assert_eq!(report.files, 1);
    assert_eq!(seen, 3);
    assert!(dst.join("drive_c/windows/a.dll").is_file());
    assert!(!dst.join("bottle.yml").exists());
    assert!(!dst.join("bottle.yml.bak").exists());
    assert_eq!(copy::tree_size(&src)?, 5);
    assert!(copy::free_space(&scratch.0)? > 0);
    Ok(())
}

#[test]
fn failed_copy_removes_partial() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("fail")?;
    let (src, dst) = (scratch.0.join("src"), scratch.0.join("dst"));
    tree(&src)?;
    let locked = src.join("drive_c/locked.dat");
    fs::write(&locked, b"secret")?;
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000))?;
    if fs::read(&locked).is_ok() {
        return Ok(()); // running as root: nothing is unreadable
    }
    let error = copy::real_tree(&src, &dst, &[], &mut |_| {}, &CancellationToken::new());
    assert!(matches!(error, Err(CopyError::Io { .. })), "{error:?}");
    assert!(!dst.exists());
    assert!(!scratch.0.join("dst.partial").exists());
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644))?;
    let error = copy::real_tree(&src, &dst, &[], &mut |_| {}, &cancelled);
    assert!(matches!(error, Err(CopyError::Cancelled)), "{error:?}");
    assert!(!scratch.0.join("dst.partial").exists());
    Ok(())
}

#[test]
fn copy_never_follows_escaping_link() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("link")?;
    let (src, dst, outside) = (
        scratch.0.join("src"),
        scratch.0.join("dst"),
        scratch.0.join("outside"),
    );
    tree(&src)?;
    fs::create_dir_all(&outside)?;
    fs::write(outside.join("private.txt"), b"mine")?;
    std::os::unix::fs::symlink(&outside, src.join("esc"))?;
    copy::real_tree(&src, &dst, &[], &mut |_| {}, &CancellationToken::new())?;
    let copied = fs::symlink_metadata(dst.join("esc"))?;
    assert!(copied.file_type().is_symlink());
    assert_eq!(fs::read_link(dst.join("esc"))?, outside);
    assert_eq!(copy::tree_size(&dst)?, 5);
    Ok(())
}

#[test]
fn checksum_mismatch_installs_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("sum")?;
    let archive = scratch.0.join("runner.tar");
    fs::write(&archive, b"not what was promised")?;
    let dest = scratch.0.join("runner");
    let wrong = "0".repeat(128);
    let error = extract::install(
        Path::new("/nonexistent/tar"),
        &archive,
        Some((&wrong, ChecksumKind::Sha512)),
        &dest,
    )
    .err()
    .ok_or("expected an error")?;
    assert!(
        matches!(
            error,
            ExtractError::Download(DownloadError::Checksum { .. })
        ),
        "{error:?}"
    );
    assert!(!dest.exists());
    assert!(!scratch.0.join("runner.staging").exists());
    Ok(())
}

#[test]
fn verify_accepts_the_right_digest() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("digest")?;
    let file = scratch.0.join("f");
    fs::write(&file, b"abc")?;
    let sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    download::verify(&file, &sha256.to_uppercase(), ChecksumKind::Sha256)?;
    // A source that declared the wrong kind is still checked by the digest's length.
    download::verify(&file, sha256, ChecksumKind::Sha512)?;
    assert_eq!(
        download::sum_for(&format!("{sha256}  runner.tar.gz\n"), "runner.tar.gz").as_deref(),
        Some(sha256)
    );
    assert_eq!(
        download::sum_for("abc  other.tar.gz\n", "runner.tar.gz"),
        None
    );
    assert_eq!(
        download::sum_for("abc\n", "runner.tar.gz").as_deref(),
        Some("abc")
    );
    Ok(())
}

fn host_tar() -> Option<PathBuf> {
    tools::which(&std::env::var_os("PATH")?, "tar")
}

#[test]
fn escaping_archive_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let Some(tar) = host_tar() else { return Ok(()) };
    let scratch = Scratch::tmp("escape")?;
    let build = scratch.0.join("build");
    fs::create_dir_all(build.join("top"))?;
    std::os::unix::fs::symlink("../../outside", build.join("top/esc"))?;
    let archive = scratch.0.join("a.tar");
    let made = Command::new(&tar)
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(&build)
        .arg("top")
        .status()?;
    assert!(made.success());
    let staging = scratch.0.join("staging");
    let error = extract::untar(&tar, &archive, &staging)
        .err()
        .ok_or("expected an error")?;
    assert!(matches!(error, ExtractError::Unsafe(_)), "{error:?}");
    assert!(!staging.exists());
    Ok(())
}

#[test]
fn untar_returns_its_one_folder() -> Result<(), Box<dyn std::error::Error>> {
    let Some(tar) = host_tar() else { return Ok(()) };
    let scratch = Scratch::tmp("untar")?;
    let build = scratch.0.join("build");
    fs::create_dir_all(build.join("GE-Proton/files/bin"))?;
    fs::write(build.join("GE-Proton/files/bin/wine"), b"")?;
    let archive = scratch.0.join("a.tar");
    assert!(Command::new(&tar)
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(&build)
        .arg("GE-Proton")
        .status()?
        .success());
    let dest = scratch.0.join("runners/GE-Proton");
    fs::create_dir_all(scratch.0.join("runners"))?;
    extract::install(&tar, &archive, None, &dest)?;
    assert!(dest.join("files/bin/wine").is_file());
    assert!(!scratch.0.join("runners/GE-Proton.staging").exists());
    Ok(())
}

#[test]
fn fetch_respects_max_bytes() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("fetch")?;
    let curl = script(
        &scratch.0,
        "curl",
        r#"while [ $# -gt 0 ]; do [ "$1" = --output ] && out="$2"; shift; done
head -c 5000 /dev/zero > "$out""#,
    )?;
    let dest = scratch.0.join("runner.tar.gz");
    let error = download::fetch(
        &curl,
        "https://example.invalid/r.tar.gz",
        &dest,
        1000,
        &mut |_| {},
        &CancellationToken::new(),
    )
    .err()
    .ok_or("expected an error")?;
    assert!(
        matches!(error, DownloadError::TooLarge { limit: 1000 }),
        "{error:?}"
    );
    assert!(!dest.exists());
    assert!(!scratch.0.join("runner.tar.gz.part").exists());

    let small = download::fetch(
        &curl,
        "https://example.invalid/r.tar.gz",
        &dest,
        10_000,
        &mut |_| {},
        &CancellationToken::new(),
    )?;
    assert_eq!(fs::metadata(small)?.len(), 5000);
    let plain = download::fetch(
        &curl,
        "http://example.invalid/r",
        &scratch.0.join("x"),
        10,
        &mut |_| {},
        &CancellationToken::new(),
    );
    assert!(matches!(plain, Err(DownloadError::NotHttps(_))));
    Ok(())
}

#[test]
fn wine_version_times_out() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("wine")?;
    let slow = script(&scratch.0, "wine", "exec sleep 5")?;
    let error = wine::version_within(&slow, Duration::from_millis(300))
        .err()
        .ok_or("expected an error")?;
    assert!(
        matches!(error, wine::WineError::Child(ChildError::TimedOut { .. })),
        "{error:?}"
    );
    let quick = script(&scratch.0, "wine64", "echo wine-10.0-20260425 '(CachyOS)'")?;
    let version = wine::version_within(&quick, Duration::from_secs(5))?;
    assert_eq!((version.major(), version.minor()), (10, 0));
    Ok(())
}

#[test]
fn winetricks_list_parses_categories() {
    let text = "===== apps =====\n\
3m_library               3M Cloud Library (3M Company, 2015) [downloadable]\n\
===== dlls =====\n\
d3dx9                    MS d3dx9_??.dll from DirectX 9 redistributable (Microsoft, 2010) [downloadable]\n\
vcrun2022                Visual C++ 2015-2022 libraries (Microsoft, 2022) [downloadable]\n\
\n\
===== fonts =====\n\
corefonts                MS Arial, Courier, Times fonts (Microsoft, 2008) [downloadable]\n";
    let verbs = winetricks::parse_verbs(text);
    assert_eq!(verbs.len(), 4);
    assert_eq!(verbs[1].name, "d3dx9");
    assert_eq!(verbs[1].category, "dlls");
    assert_eq!(
        verbs[2].title,
        "Visual C++ 2015-2022 libraries (Microsoft, 2022) [downloadable]"
    );
    assert_eq!(verbs[3].category, "fonts");
}

#[test]
fn tools_check_reports_missing() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("tools")?;
    script(&scratch.0, "curl", "exit 0")?;
    fs::write(scratch.0.join("tar"), b"not executable")?;
    let found = tools::check(scratch.0.as_os_str());
    assert_eq!(found.curl, Some(scratch.0.join("curl")));
    assert_eq!(found.tar, None);
    assert_eq!(
        found.missing(),
        ["cabextract", "unzip", "7z", "tar", "bash", "bwrap"]
    );
    assert_eq!(found.launch().gamescope, None);
    Ok(())
}

#[test]
fn apply_installs_keeps_the_first_backup() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("dlls")?;
    let component = scratch.0.join("dxvk/x64/d3d11.dll");
    fs::create_dir_all(component.parent().ok_or("no parent")?)?;
    fs::write(&component, b"dxvk")?;
    let system32 = scratch.0.join("prefix/drive_c/windows/system32");
    fs::create_dir_all(&system32)?;
    fs::write(system32.join("d3d11.dll"), b"wine")?;
    let plan = LaunchPlan {
        argv: Vec::new(),
        outside: 0,
        env: Vec::new(),
        cwd: PathBuf::new(),
        dll_installs: vec![
            DllInstall {
                from: component.clone(),
                to: system32.join("d3d11.dll"),
                backup: system32.join("d3d11.dll.bck"),
            },
            DllInstall {
                from: scratch.0.join("dxvk/x64/d3d8.dll"),
                to: system32.join("d3d8.dll"),
                backup: system32.join("d3d8.dll.bck"),
            },
        ],
        proton_sync: Vec::new(),
        registry: Vec::new(),
        warnings: Vec::new(),
    };
    assert_eq!(prefix::apply_installs(&plan)?.copied, 1);
    assert_eq!(fs::read(system32.join("d3d11.dll"))?, b"dxvk");
    assert_eq!(fs::read(system32.join("d3d11.dll.bck"))?, b"wine");
    assert!(!system32.join("d3d8.dll").exists());
    // Already in place: nothing copied, the backup untouched.
    assert_eq!(prefix::apply_installs(&plan)?.copied, 0);
    fs::write(&component, b"dxvk2")?;
    assert_eq!(prefix::apply_installs(&plan)?.copied, 1);
    assert_eq!(fs::read(system32.join("d3d11.dll.bck"))?, b"wine");
    Ok(())
}

#[test]
fn output_survives_a_grandchild_holding_the_pipe() -> Result<(), Box<dyn std::error::Error>> {
    // A wineserver left behind keeps stderr open after its parent exits.
    let mut command = std::process::Command::new("sh");
    command.args(["-c", "echo failed-here >&2; sleep 3 & exit 1"]);
    let limits = pirita_io::child::Limits {
        timeout: std::time::Duration::from_secs(5),
        max_output: 4096,
    };
    let started = std::time::Instant::now();
    let output = pirita_io::child::run(command, limits, None, &mut || true)?;
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("failed-here"));
    Ok(())
}

#[test]
fn fetch_starts_with_q_so_curlrc_is_not_read() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::tmp("fetch-q")?;
    let record = scratch.0.join("first");
    let curl = script(
        &scratch.0,
        "curl",
        &format!(
            "printf '%s' \"$1\" > '{}'\nwhile [ $# -gt 0 ]; do [ \"$1\" = --output ] && out=\"$2\"; shift; done\nprintf x > \"$out\"",
            record.display()
        ),
    )?;
    download::fetch(
        &curl,
        "https://example.invalid/r",
        &scratch.0.join("r"),
        100,
        &mut |_| {},
        &CancellationToken::new(),
    )?;
    assert_eq!(fs::read_to_string(record)?, "-q");
    Ok(())
}
