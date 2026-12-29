//! Fixtures built in code: a minimal PE, icons, launchers, a shortcut.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::{ImageFormat, Rgba, RgbaImage};

use crate::{art_in, handles, icons::Dirs, programs::Index, tag, Art, ArtError};

mod containers;

type Test = Result<(), Box<dyn std::error::Error>>;

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Scratch> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "fileart-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Scratch(dir))
    }

    fn write(&self, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        let path = self.0.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, bytes)?;
        Ok(path)
    }

    fn dirs(&self) -> Dirs {
        Dirs {
            roots: vec![self.0.join("user/icons"), self.0.join("system/icons")],
            pixmaps: self.0.join("pixmaps"),
            themes: vec!["hicolor".to_owned()],
        }
    }

    fn art(&self, path: &Path, side: u32) -> Result<Option<Art>, ArtError> {
        let index = Index::scan(&[self.0.join("applications")], &[self.0.join("bin")]);
        art_in(path, side, &self.dirs(), || &index)
    }

    /// The colour in the middle of the picture, when there is one.
    fn centre(&self, path: &Path) -> Result<Option<[u8; 4]>, ArtError> {
        Ok(self.art(path, 64)?.map(|art| centre(&art)))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn centre(art: &Art) -> [u8; 4] {
    let middle = (art.side / 2 * art.side + art.side / 2) as usize * 4;
    let mut pixel = [0; 4];
    pixel.copy_from_slice(&art.rgba[middle..middle + 4]);
    pixel
}

fn png(width: u32, height: u32, colour: [u8; 4]) -> Result<Vec<u8>, image::ImageError> {
    let mut bytes = Cursor::new(Vec::new());
    RgbaImage::from_pixel(width, height, Rgba(colour)).write_to(&mut bytes, ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

/// ICONDIR entry head of a square `side` image.
fn head(side: u8) -> [u8; 8] {
    [side, side, 0, 0, 1, 0, 32, 0]
}

fn ico(images: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut file = vec![0, 0, 1, 0, images.len() as u8, 0];
    let mut at = 6 + 16 * images.len();
    for (side, data) in images {
        file.extend_from_slice(&head(*side));
        file.extend_from_slice(&(data.len() as u32).to_le_bytes());
        file.extend_from_slice(&(at as u32).to_le_bytes());
        at += data.len();
    }
    for (_, data) in images {
        file.extend_from_slice(data);
    }
    file
}

const RSRC_RVA: u32 = 0x1000;
const RSRC_AT: usize = 0x200;

/// A PE32+ whose one section holds an icon group over `images`.
fn pe(images: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let count = images.len();
    let dir = |entries: &[(u32, u32)]| {
        let mut bytes = vec![0u8; 16];
        bytes[14..16].copy_from_slice(&(entries.len() as u16).to_le_bytes());
        for (id, target) in entries {
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&target.to_le_bytes());
        }
        bytes
    };
    // Root, the icon type, the group type, then one data entry per resource.
    let root_len = 16 + 2 * 8;
    let icons_at = root_len;
    let groups_at = icons_at + 16 + count * 8;
    let leaves_at = groups_at + 16 + 8;
    let data_at = leaves_at + (count + 1) * 16;
    let high = 1u32 << 31;
    let mut tree = dir(&[(3, high | icons_at as u32), (14, high | groups_at as u32)]);
    let icon_entries: Vec<(u32, u32)> = (0..count)
        .map(|i| (i as u32 + 1, (leaves_at + i * 16) as u32))
        .collect();
    tree.extend(dir(&icon_entries));
    tree.extend(dir(&[(1, (leaves_at + count * 16) as u32)]));
    let mut group = vec![0, 0, 1, 0, count as u8, 0];
    for (i, (side, data)) in images.iter().enumerate() {
        group.extend_from_slice(&head(*side));
        group.extend_from_slice(&(data.len() as u32).to_le_bytes());
        group.extend_from_slice(&(i as u16 + 1).to_le_bytes());
    }
    let mut blobs = Vec::new();
    for data in images.iter().map(|(_, data)| data).chain([&group]) {
        let rva = RSRC_RVA + (data_at + blobs.len()) as u32;
        for word in [rva, data.len() as u32, 0, 0] {
            tree.extend_from_slice(&word.to_le_bytes());
        }
        blobs.extend_from_slice(data);
    }
    tree.extend(blobs);

    let mut file = vec![0u8; RSRC_AT];
    let put = |file: &mut Vec<u8>, at: usize, bytes: &[u8]| {
        file[at..at + bytes.len()].copy_from_slice(bytes);
    };
    put(&mut file, 0, b"MZ");
    put(&mut file, 0x3c, &0x40u32.to_le_bytes());
    put(&mut file, 0x40, b"PE\0\0");
    put(&mut file, 0x46, &1u16.to_le_bytes());
    put(&mut file, 0x54, &136u16.to_le_bytes());
    let optional = 0x58;
    put(&mut file, optional, &0x20bu16.to_le_bytes());
    put(&mut file, optional + 108, &3u32.to_le_bytes());
    put(&mut file, optional + 128, &RSRC_RVA.to_le_bytes());
    let section = optional + 136;
    put(&mut file, section + 12, &RSRC_RVA.to_le_bytes());
    put(&mut file, section + 16, &(tree.len() as u32).to_le_bytes());
    put(&mut file, section + 20, &(RSRC_AT as u32).to_le_bytes());
    file.extend(tree);
    file
}

fn two_icons() -> Result<Vec<(u8, Vec<u8>)>, image::ImageError> {
    Ok(vec![(16, png(16, 16, RED)?), (48, png(48, 48, BLUE)?)])
}

#[test]
fn handles_and_tag_by_name() {
    for name in [
        "a.exe",
        "a.DLL",
        "a.ico",
        "a.desktop",
        "a.sh",
        "a.x86_64",
        "a.lnk",
        "program",
        "a.odt",
        "a.ods",
        "a.odp",
        "a.docx",
        "a.xlsx",
        "a.pptx",
        "a.epub",
        "a.cbz",
        "a.apk",
        "a.pdf",
        "a.AppImage",
    ] {
        assert!(handles(Path::new(name)), "{name}");
    }
    for name in ["a.exe", "a.desktop", "a.apk", "a.AppImage", "program"] {
        assert_eq!(tag(Path::new(name)), None, "{name}");
    }
    for name in ["a.txt", "a.png", "a.msi"] {
        assert!(!handles(Path::new(name)), "{name}");
    }
    for extension in [
        "pdf", "odt", "ods", "odp", "docx", "xlsx", "pptx", "epub", "cbz",
    ] {
        let name = format!("a.{extension}");
        let wanted = extension.to_uppercase();
        assert_eq!(tag(Path::new(&name)), Some(wanted.as_str()));
    }
    assert_eq!(tag(Path::new("a.Docx")), Some("DOCX"));
}

#[test]
fn a_program_shows_its_largest_icon() -> Test {
    let scratch = Scratch::new()?;
    let exe = scratch.write("game.exe", &pe(&two_icons()?))?;
    assert_eq!(scratch.centre(&exe)?, Some(BLUE));
    let dll = scratch.write("game.dll", &pe(&two_icons()?))?;
    assert_eq!(scratch.centre(&dll)?, Some(BLUE));
    Ok(())
}

#[test]
fn a_picture_is_centred_and_never_scaled_up() -> Test {
    let scratch = Scratch::new()?;
    let file = scratch.write("small.ico", &ico(&[(8, png(8, 8, RED)?)]))?;
    let art = scratch.art(&file, 32)?.ok_or("no art")?;
    assert_eq!((art.side, art.rgba.len()), (32, 32 * 32 * 4));
    assert_eq!(centre(&art), RED);
    assert_eq!(&art.rgba[..4], &[0; 4]);
    let opaque = art.rgba.chunks_exact(4).filter(|p| p[3] == 255).count();
    assert_eq!(opaque, 64);
    let shrunk = scratch.art(&file, 4)?.ok_or("no art")?;
    assert_eq!(shrunk.side, 4);
    assert!(matches!(scratch.art(&file, 0), Err(ArtError::Side(0))));
    Ok(())
}

#[test]
fn an_ico_shows_its_largest_image() -> Test {
    let scratch = Scratch::new()?;
    let file = scratch.write("a.ico", &ico(&two_icons()?))?;
    assert_eq!(scratch.centre(&file)?, Some(BLUE));
    Ok(())
}

#[test]
fn a_picture_with_nothing_to_see_is_none() -> Test {
    let scratch = Scratch::new()?;
    let clear = scratch.write("a.ico", &ico(&[(8, png(8, 8, [255, 0, 0, 0])?)]))?;
    assert_eq!(scratch.art(&clear, 16)?, None);
    Ok(())
}

#[test]
fn truncated_and_lying_files_never_panic() -> Test {
    let scratch = Scratch::new()?;
    let images = two_icons()?;
    for (name, whole) in [("a.exe", pe(&images)), ("a.ico", ico(&images))] {
        for length in 0..whole.len() {
            let path = scratch.write(name, &whole[..length])?;
            let _ = scratch.art(&path, 16);
        }
        // Every word overwritten with huge values: offsets, counts, sizes.
        for at in (0..whole.len().saturating_sub(4)).step_by(2) {
            let mut lying = whole.clone();
            lying[at..at + 4].copy_from_slice(&[0xf0, 0xff, 0xff, 0xff]);
            let path = scratch.write(name, &lying)?;
            let _ = scratch.art(&path, 16);
        }
    }
    let empty = scratch.write("empty.exe", b"")?;
    assert_eq!(scratch.art(&empty, 16)?, None);
    Ok(())
}

#[test]
fn what_is_not_a_regular_file_is_refused() -> Test {
    let scratch = Scratch::new()?;
    for name in ["pipe.exe", "pipe.ico", "pipe.sh", "pipe"] {
        let fifo = scratch.0.join(name);
        let made = std::process::Command::new("mkfifo").arg(&fifo).status()?;
        assert!(made.success());
        assert!(scratch.art(&fifo, 16).is_err(), "{name}");
    }
    Ok(())
}

#[test]
fn a_launcher_shows_its_icon() -> Test {
    let scratch = Scratch::new()?;
    scratch.write(
        "system/icons/hicolor/256x256/apps/game.png",
        &png(256, 256, RED)?,
    )?;
    scratch.write(
        "system/icons/hicolor/48x48/apps/game.png",
        &png(48, 48, BLUE)?,
    )?;
    let named = scratch.write(
        "a.desktop",
        b"[Desktop Entry]\nType=Application\nIcon=game\n",
    )?;
    assert_eq!(scratch.centre(&named)?, Some(RED));
    // The user's folder wins over the system's.
    scratch.write(
        "user/icons/hicolor/48x48/apps/game.png",
        &png(48, 48, BLUE)?,
    )?;
    assert_eq!(scratch.centre(&named)?, Some(BLUE));

    let own = scratch.write("own.png", &png(16, 16, RED)?)?;
    let body = format!(
        "[Desktop Entry]\nType=Application\nIcon={}\n",
        own.display()
    );
    let absolute = scratch.write("b.desktop", body.as_bytes())?;
    assert_eq!(scratch.centre(&absolute)?, Some(RED));

    scratch.write("pixmaps/old.png", &png(16, 16, BLUE)?)?;
    let flat = scratch.write(
        "c.desktop",
        b"[Desktop Entry]\nType=Application\nIcon=old\n",
    )?;
    assert_eq!(scratch.centre(&flat)?, Some(BLUE));

    let none = scratch.write(
        "d.desktop",
        b"[Desktop Entry]\nType=Application\nIcon=nope\n",
    )?;
    assert_eq!(scratch.centre(&none)?, None);
    Ok(())
}

#[test]
fn an_elf_or_script_shows_the_icon_of_the_entry_that_runs_it() -> Test {
    let scratch = Scratch::new()?;
    scratch.write("pixmaps/elf.png", &png(16, 16, RED)?)?;
    scratch.write("pixmaps/sh.png", &png(16, 16, BLUE)?)?;
    let elf = scratch.write("bin/tool", b"\x7fELF rest")?;
    let script = scratch.write("game/start.sh", b"echo")?;
    let other = scratch.write("bin/other", b"\x7fELF rest")?;
    let text = scratch.write("bin/README", b"words")?;
    scratch.write(
        "applications/tool.desktop",
        b"[Desktop Entry]\nType=Application\nName=T\nExec=env A=1 tool %U\nIcon=elf\n",
    )?;
    let body = format!(
        "[Desktop Entry]\nType=Application\nName=S\nExec=sh \"{}\"\nIcon=sh\n",
        script.display()
    );
    scratch.write("applications/start.desktop", body.as_bytes())?;
    assert_eq!(scratch.centre(&elf)?, Some(RED));
    assert_eq!(scratch.centre(&script)?, Some(BLUE));
    assert_eq!(scratch.centre(&other)?, None);
    assert_eq!(scratch.centre(&text)?, None);
    Ok(())
}

/// A `.lnk` whose LinkInfo holds `target` (ANSI).
fn lnk(target: &str) -> Vec<u8> {
    let mut file = vec![0u8; 0x4c];
    file[0..4].copy_from_slice(&0x4cu32.to_le_bytes());
    file[0x14..0x18].copy_from_slice(&2u32.to_le_bytes());
    let base = 0x1cu32;
    let suffix = base + target.len() as u32 + 1;
    for word in [suffix + 1, 0x1c, 1, 0, base, 0, suffix] {
        file.extend_from_slice(&word.to_le_bytes());
    }
    file.extend_from_slice(target.as_bytes());
    file.extend_from_slice(&[0, 0]);
    file
}

#[test]
fn a_program_others_launch_things_through_shows_no_icon() -> Test {
    let scratch = Scratch::new()?;
    scratch.write("pixmaps/own.png", &png(16, 16, RED)?)?;
    scratch.write("pixmaps/game.png", &png(16, 16, BLUE)?)?;
    let launcher = scratch.write("bin/steam", b"\x7fELF rest")?;
    let shared = scratch.write("bin/engine", b"\x7fELF rest")?;
    let runner = scratch.write("bin/wine", b"\x7fELF rest")?;
    for (file, exec, icon) in [
        ("game", "steam steam://rungameid/1", "game"),
        ("steam", "steam %U", "own"),
        ("one", "engine", "own"),
        ("two", "engine", "game"),
        ("app", "wine app.exe", "game"),
    ] {
        let body =
            format!("[Desktop Entry]\nType=Application\nName={file}\nExec={exec}\nIcon={icon}\n");
        scratch.write(&format!("applications/{file}.desktop"), body.as_bytes())?;
    }
    assert_eq!(scratch.centre(&launcher)?, Some(RED));
    assert_eq!(scratch.centre(&shared)?, None);
    assert_eq!(scratch.centre(&runner)?, None);
    Ok(())
}

#[test]
fn a_shortcut_shows_its_target_only_inside_a_prefix() -> Test {
    let scratch = Scratch::new()?;
    scratch.write("prefix/drive_c/Game/game.exe", &pe(&two_icons()?))?;
    scratch.write("secret.exe", &pe(&two_icons()?))?;
    let link = lnk("C:\\game\\GAME.EXE");
    let inside = scratch.write("prefix/drive_c/menu/Game.lnk", &link)?;
    assert_eq!(scratch.centre(&inside)?, Some(BLUE));
    let outside = scratch.write("Game.lnk", &link)?;
    assert_eq!(scratch.centre(&outside)?, None);
    let climbing = scratch.write("prefix/drive_c/up.lnk", &lnk("C:\\..\\..\\secret.exe"))?;
    assert_eq!(scratch.centre(&climbing)?, None);
    Ok(())
}

#[test]
fn trimming_drops_the_padding_and_keeps_the_picture_centred() {
    // A 2 by 4 picture centred on an 8 px canvas.
    let mut rgba = vec![0u8; 8 * 8 * 4];
    for y in 2..6 {
        for x in 3..5 {
            rgba[(y * 8 + x) * 4 + 3] = 255;
        }
    }
    let kept = Art { rgba, side: 8 }.trimmed();
    assert_eq!((kept.side, kept.rgba.len()), (4, 4 * 4 * 4));
    let visible: Vec<usize> = (0..16).filter(|at| kept.rgba[at * 4 + 3] != 0).collect();
    assert_eq!(visible, [1, 2, 5, 6, 9, 10, 13, 14]);
    let empty = Art {
        rgba: vec![0; 16],
        side: 2,
    };
    assert_eq!(empty.clone().trimmed(), empty);
}
