//! The shortcuts an installer leaves, and the bounded `.lnk` reader under them.

use std::fs;

use pirita_io::shortcuts::{list_lnks, new_candidates};

use crate::library::Scratch;

/// A `.lnk` with a LinkInfo that holds `base` and `suffix` (ANSI).
fn lnk(base: &str, suffix: &str) -> Vec<u8> {
    let mut header = vec![0u8; 0x4c];
    header[0..4].copy_from_slice(&0x4cu32.to_le_bytes());
    header[0x14..0x18].copy_from_slice(&2u32.to_le_bytes());
    let base_at = 0x1cu32;
    let suffix_at = base_at + base.len() as u32 + 1;
    let size = suffix_at + suffix.len() as u32 + 1;
    let mut info = Vec::new();
    for word in [size, 0x1c, 1, 0, base_at, 0, suffix_at] {
        info.extend_from_slice(&word.to_le_bytes());
    }
    info.extend_from_slice(base.as_bytes());
    info.push(0);
    info.extend_from_slice(suffix.as_bytes());
    info.push(0);
    header.extend(info);
    header
}

#[test]
fn lnk_target_parse_bounded() -> Result<(), Box<dyn std::error::Error>> {
    let good = lnk("C:\\Program Files\\Game\\", "game.exe");
    assert_eq!(
        celestina_fileart::lnk::lnk_target(&good).as_deref(),
        Some("C:\\Program Files\\Game\\game.exe")
    );
    // Too short, wrong magic, no LinkInfo, no local path.
    assert_eq!(celestina_fileart::lnk::lnk_target(&good[..30]), None);
    let mut wrong = good.clone();
    wrong[0] = 0;
    assert_eq!(celestina_fileart::lnk::lnk_target(&wrong), None);
    let mut none = good.clone();
    none[0x14] = 0;
    assert_eq!(celestina_fileart::lnk::lnk_target(&none), None);
    let mut remote = good.clone();
    remote[0x4c + 8] = 0;
    assert_eq!(celestina_fileart::lnk::lnk_target(&remote), None);
    // Offsets that point outside the LinkInfo, and a LinkInfo larger than the file.
    let mut out = good.clone();
    out[0x4c + 16..0x4c + 20].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
    assert_eq!(celestina_fileart::lnk::lnk_target(&out), None);
    let mut big = good.clone();
    big[0x4c..0x4c + 4].copy_from_slice(&0x00ff_ffffu32.to_le_bytes());
    assert_eq!(celestina_fileart::lnk::lnk_target(&big), None);
    // Unterminated strings are refused.
    let mut open = good.clone();
    let last = open.len() - 1;
    open[last] = b'x';
    assert_eq!(celestina_fileart::lnk::lnk_target(&open), None);
    // Over the bound, whatever it holds.
    let mut huge = good;
    huge.resize(celestina_fileart::lnk::MAX_LNK_BYTES as usize + 1, 0);
    assert_eq!(celestina_fileart::lnk::lnk_target(&huge), None);
    // The reader stops at the bound too.
    let scratch = Scratch::new("lnk-bound")?;
    let path = scratch.0.join("big.lnk");
    fs::write(&path, &huge)?;
    assert_eq!(celestina_fileart::lnk::read_lnk(&path), None);
    Ok(())
}

#[test]
fn new_lnk_listed_after_installer() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("installer")?;
    let prefix = scratch.0.join("prefix");
    let menu = prefix.join("drive_c/ProgramData/Microsoft/Windows/Start Menu/Programs");
    let user = prefix
        .join("drive_c/users/toni/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Juego");
    fs::create_dir_all(&menu)?;
    fs::create_dir_all(&user)?;
    fs::create_dir_all(prefix.join("drive_c/Program Files/Juego"))?;
    fs::write(prefix.join("drive_c/Program Files/Juego/juego.exe"), b"MZ")?;
    fs::write(
        prefix.join("drive_c/Program Files/Juego/unins000.exe"),
        b"MZ",
    )?;
    // Already there before the installer ran.
    fs::write(
        menu.join("Old.lnk"),
        lnk("C:\\Program Files\\Juego\\", "juego.exe"),
    )?;
    let before = list_lnks(&prefix);
    assert_eq!(before.len(), 1);
    // The installer leaves two shortcuts, an uninstaller and one to a missing file.
    fs::write(
        user.join("Juego.lnk"),
        lnk("C:\\PROGRAM FILES\\juego\\", "JUEGO.EXE"),
    )?;
    fs::write(
        user.join("Desinstalar Juego.lnk"),
        lnk("C:\\Program Files\\Juego\\", "unins000.exe"),
    )?;
    fs::write(user.join("Fantasma.lnk"), lnk("C:\\Nada\\", "fantasma.exe"))?;
    fs::write(user.join("Notes.txt"), b"x")?;
    let found = new_candidates(&prefix, &before);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].name, "Juego");
    assert_eq!(found[0].windows, "C:\\PROGRAM FILES\\juego\\JUEGO.EXE");
    assert_eq!(
        found[0].exe,
        prefix.join("drive_c/Program Files/Juego/juego.exe")
    );
    // Nothing is new when nothing changed.
    assert!(new_candidates(&prefix, &list_lnks(&prefix)).is_empty());
    // Only the C: drive maps, and only to files that exist.
    assert_eq!(
        celestina_fileart::lnk::windows_to_host(&prefix, "D:\\x.exe"),
        None
    );
    assert_eq!(
        celestina_fileart::lnk::windows_to_host(&prefix, "C:\\Program Files\\Nope.exe"),
        None
    );
    Ok(())
}
