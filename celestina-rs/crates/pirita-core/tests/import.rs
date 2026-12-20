//! Bottles import: bottle.yml and library.yml fixtures, limits and hostile input.

use std::path::{Path, PathBuf};

use pirita_core::import::{
    read_bottle_with, read_library, read_library_icons, ImportError, ImportedBottle,
};
use pirita_core::{ProgramId, Setting, Version};

const JUEGOS: &str = include_str!("fixtures/bottles/Juegos/bottle.yml");
const LIBRARY: &str = include_str!("fixtures/bottles/library.yml");

fn juegos() -> ImportedBottle {
    read_bottle_with(JUEGOS, Path::new("/bottles/Juegos"), |_| true).expect("fixture imports")
}

fn program<'a>(b: &'a ImportedBottle, name: &str) -> &'a pirita_core::Program {
    b.programs
        .iter()
        .find(|p| p.name == name)
        .expect("program present")
}

#[test]
fn juegos_fixture_maps_runner_and_components() {
    let b = juegos();
    assert_eq!(b.runner_name, "Proton-CachyOS Latest");
    assert_eq!(b.bottle.base.runner.0, "Proton-CachyOS Latest");
    assert_eq!(b.bottle.base.dxvk, Some(Version("dxvk-3.1.1".into())));
    assert_eq!(
        b.bottle.base.vkd3d,
        Some(Version("vkd3d-proton-3.1".into()))
    );
    assert_eq!(b.dxvk.as_deref(), Some("dxvk-3.1.1"));
    assert_eq!(b.vkd3d.as_deref(), Some("vkd3d-proton-3.1"));
    assert_eq!(b.bottle.windows, "win10");
    assert_eq!(b.bottle.slug.as_str(), "juegos");
    assert_eq!(b.bottle.dependencies.len(), 2);
    assert_eq!(
        b.bottle
            .base
            .env
            .get("WINE_FULLSCREEN_FSR")
            .map(String::as_str),
        Some("1")
    );
    assert!(b.bottle.base.wayland && b.bottle.base.mangohud && b.bottle.base.gamemode);
    assert_eq!(b.bottle.base.gamescope.game, (1920, 1080));
    // removed program skipped; launcher grouped: 4 programs remain
    assert_eq!(b.programs.len(), 4);
}

#[test]
fn program_nulls_inherit() {
    let b = juegos();
    let p = program(&b, "Normal Game");
    assert!(p.settings.dxvk.is_inherit());
    assert!(p.settings.vkd3d.is_inherit());
    assert!(p.settings.gamescope.is_inherit());
    assert!(p.settings.sync.is_inherit());
    assert_eq!(p.args, "-windowed");
}

#[test]
fn program_false_dxvk_is_own_off() {
    let b = juegos();
    let p = program(&b, "Old DX9 Game");
    assert_eq!(p.settings.dxvk, Setting::Own(None));
    assert_eq!(p.settings.vkd3d, Setting::Own(None));
    assert_eq!(p.settings.env.get("FOO").map(String::as_str), Some("bar"));
}

#[test]
fn arguments_ignored_when_disabled() {
    let b = juegos();
    assert_eq!(program(&b, "No Args").args, "");
}

#[test]
fn launcher_grouped_under_game() {
    let b = juegos();
    assert!(b.programs.iter().all(|p| p.name != "Victoria 3 Launcher"));
    let v3 = program(&b, "Victoria 3");
    assert_eq!(v3.secondary.len(), 1);
    assert_eq!(v3.secondary[0].name, "Victoria 3 Launcher");
    assert_eq!(
        v3.secondary[0].exe,
        PathBuf::from("/games/Victoria3/binaries/launcher.exe")
    );
}

#[test]
fn import_keeps_unknown_keys_unmapped() {
    let b = juegos();
    assert_eq!(
        b.bottle.base.unmapped.get("lsfg_vk").map(String::as_str),
        Some("false")
    );
    assert_eq!(
        b.bottle.base.unmapped.get("custom_dpi").map(String::as_str),
        Some("96")
    );
    assert!(b.bottle.base.unmapped.contains_key("versioning_automatic"));
}

#[test]
fn import_rejects_oversized_yaml() {
    let big = format!("Name: x\nPad: {}\n", "a".repeat(2 * 1024 * 1024));
    let err = read_bottle_with(&big, Path::new("/b"), |_| true).expect_err("too large");
    assert!(matches!(err, ImportError::TooLarge(_)));
}

#[test]
fn import_missing_executable_marks_program_broken() {
    let b = read_bottle_with(JUEGOS, Path::new("/bottles/Juegos"), |p| {
        p != Path::new("/games/Normal/game.exe")
    })
    .expect("imports");
    assert!(program(&b, "Normal Game").broken);
    assert!(!program(&b, "No Args").broken);
    assert!(b
        .warnings
        .iter()
        .any(|w| w.message.contains("does not exist")));
}

#[test]
fn library_maps_thumbnail_to_grid_file() {
    let covers = read_library(LIBRARY, Path::new("/data/bottles-root"));
    assert_eq!(
        covers,
        vec![(
            ProgramId("11111111-1111-1111-1111-111111111111".into()),
            PathBuf::from("/data/bottles-root/bottles/Juegos/grids/normal.png"),
        )]
    );
}

#[test]
fn hostile_yaml_never_panics() {
    let deep_flow = format!("a: {}{}\n", "[".repeat(200), "]".repeat(200));
    let deep_indent: String = (0..100)
        .map(|i| format!("{}k: \n", " ".repeat(i)))
        .collect();
    let dashes = format!("{}x\n", "- ".repeat(100));
    let alias = "a: &x [1,2]\nb: *x\n";
    let cases = [
        deep_flow.as_str(),
        deep_indent.as_str(),
        dashes.as_str(),
        alias,
        "\u{0}\u{1}garbage: [[{{",
        "",
        "- just\n- a list\n",
        "External_Programs: 5\nParameters: [1]\nRunner: [x]\n",
        "External_Programs:\n  a: 3\n  b: {path: 7}\n",
    ];
    for c in cases {
        let _ = read_bottle_with(c, Path::new("/b"), |_| true);
        let _ = read_library(c, Path::new("/r"));
    }
    assert_eq!(
        read_bottle_with(&deep_flow, Path::new("/b"), |_| true).expect_err("deep"),
        ImportError::TooDeep
    );
    assert_eq!(
        read_bottle_with(alias, Path::new("/b"), |_| true).expect_err("alias"),
        ImportError::Anchors
    );
    let odd = read_bottle_with(
        "External_Programs: 5\nParameters: [1]\n",
        Path::new("/b"),
        |_| true,
    )
    .expect("odd shapes still import");
    assert!(odd.programs.is_empty());
}

#[test]
fn library_prefers_entry_id_over_the_uuid_key() {
    let yaml = "9f1c0000-0000-4000-8000-000000000000:\n  id: 22222222-2222-2222-2222-222222222222\n  thumbnail: grid:a.png\n  bottle:\n    path: Juegos\n";
    let covers = read_library(yaml, Path::new("/r"));
    assert_eq!(
        covers,
        vec![(
            ProgramId("22222222-2222-2222-2222-222222222222".into()),
            PathBuf::from("/r/bottles/Juegos/grids/a.png"),
        )]
    );
}

#[test]
fn star_inside_arguments_is_not_an_alias() -> Result<(), Box<dyn std::error::Error>> {
    let yaml = "Name: x\nExternal_Programs:\n  a:\n    name: A\n    path: /g/a.exe\n    arguments: -config *.ini &x\n";
    read_bottle_with(yaml, Path::new("/b"), |_| true)?;
    for hostile in [
        "Name: x\nList: [&y a, *y]\n",
        "Name: x\nA:\n  -\t&a v\n  -\t*a\n",
        "Name: x\n? &a k\n: v\n",
        "--- &a\nName: x\n",
        "Name: x\nA: !!seq &a [x, x]\nB: !!str &b y\n",
    ] {
        assert_eq!(
            read_bottle_with(hostile, Path::new("/b"), |_| true).err(),
            Some(ImportError::Anchors),
            "{hostile:?}"
        );
    }
    Ok(())
}

#[test]
fn an_alias_bomb_is_refused_before_it_expands() {
    let mut yaml = String::from("Name: x\nl0: &a0 [x, x, x, x]\n");
    for level in 1..20 {
        let prev = level - 1;
        yaml.push_str(&format!(
            "l{level}: &a{level} [*a{prev}, *a{prev}, *a{prev}, *a{prev}]\n"
        ));
    }
    assert_eq!(
        read_bottle_with(&yaml, Path::new("/b"), |_| true).err(),
        Some(ImportError::Anchors)
    );
    assert!(read_library(&yaml, Path::new("/b")).is_empty());
}

#[test]
fn library_icons_are_rebuilt_under_the_root_from_bottles_absolute_paths() {
    // As Bottles writes it: a uuid key, the program's id under `id`, an
    // absolute icon path that may fold over two lines.
    let yaml = "00b335ba-f3fe-48ad-960e-868498a25d34:\n  bottle:\n    name: Juegos Local\n    path: Juegos\n  icon: /home/someone/bottles/bottles/Juegos/icons/Crusader\n    Kings III.png\n  id: prog-1\n  name: CK3\n\
1f0e2d3c-0000-4000-8000-000000000001:\n  bottle:\n    path: Juegos\n  icon: /elsewhere/other.png\n  id: prog-2\n\
1f0e2d3c-0000-4000-8000-000000000002:\n  bottle:\n    path: Juegos\n  icon: /x/bottles/Otra/icons/a.png\n  id: prog-3\n";
    let icons = read_library_icons(yaml, Path::new("/root"));
    assert_eq!(
        icons,
        vec![(
            ProgramId("prog-1".into()),
            PathBuf::from("/root/bottles/Juegos/icons/Crusader Kings III.png")
        )]
    );
}
