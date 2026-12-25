//! Tests of the profile registry.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use super::*;
use crate::valid_profile_id;

type Out = Result<(), Box<dyn std::error::Error>>;

fn temp_dir() -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "berilo-registry-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn profile(id: &str, name: &str, colour: &str) -> Profile {
    let mut p = Profile::new(ProfileId(id.into()), name);
    p.colour = colour.into();
    p
}

fn save(data: &Path, profiles: Vec<Profile>) -> std::io::Result<()> {
    session_io::update(data, |s| s.profiles = profiles)
}

fn pid(id: &str) -> ProfileId {
    ProfileId(id.into())
}

#[test]
fn the_registry_lists_every_saved_profile() -> Out {
    let data = temp_dir();
    assert!(list(&data).is_empty());
    save(
        &data,
        vec![
            profile("trabajo", "Trabajo", ""),
            profile("personal", "Personal", "#f3cf8e"),
        ],
    )?;
    let listed = list(&data);
    let names: Vec<&str> = listed.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Trabajo", "Personal"]);
    assert!(listed.iter().all(|p| !p.colour.is_empty()));
    assert_eq!(listed[1].colour, "#f3cf8e");
    let _ = std::fs::remove_dir_all(&data);
    Ok(())
}

#[test]
fn a_new_profile_takes_the_first_free_colour() {
    assert_eq!(first_free_colour(&[]), COLOURS[0]);
    let one = [profile("a", "A", "#6CABFF")];
    assert_eq!(first_free_colour(&one), COLOURS[1]);
    let all: Vec<Profile> = COLOURS
        .iter()
        .enumerate()
        .map(|(i, c)| profile(&format!("p{i}"), &format!("P{i}"), c))
        .collect();
    assert_eq!(first_free_colour(&all), "#6cabff");
}

#[test]
fn a_name_is_required_trimmed_and_at_most_60_chars() {
    assert_eq!(check_name("  ", &[], None), Err(NameError::Missing));
    assert_eq!(check_name("  Casa  ", &[], None), Ok("Casa".to_owned()));
    let sixty = "\u{f1}".repeat(60);
    assert_eq!(check_name(&sixty, &[], None), Ok(sixty.clone()));
    assert_eq!(
        check_name(&format!("{sixty}x"), &[], None),
        Err(NameError::TooLong)
    );
}

#[test]
fn a_name_may_not_repeat_another_ignoring_case() {
    let all = [
        profile("trabajo", "Trabajo", ""),
        profile("casa", "Casa", ""),
    ];
    assert_eq!(
        check_name("tRABAJO", &all, None),
        Err(NameError::Taken("Trabajo".to_owned()))
    );
    assert_eq!(
        check_name("casa", &all, Some(&pid("trabajo"))),
        Err(NameError::Taken("Casa".to_owned()))
    );
    assert_eq!(
        check_name("TRABAJO", &all, Some(&pid("trabajo"))),
        Ok("TRABAJO".to_owned())
    );
}

#[test]
fn the_id_is_a_unique_slug_of_the_name() -> Out {
    assert_eq!(
        slug("A\u{f1}o \u{d1}o\u{f1}o \u{e7}\u{e1}!", &[]).0,
        "ano-nono-ca"
    );
    assert_eq!(slug("  --A  b--  ", &[]).0, "a-b");
    assert_eq!(slug("\u{bf}?", &[]).0, "perfil");
    let long = slug(&"abcdefgh ".repeat(10), &[]);
    assert!(long.0.len() <= 32 && !long.0.ends_with('-'));
    assert_eq!(slug("abcdefgh-abcdefgh-abcdefgh-abcdefgh", &[]).0.len(), 32);
    assert_eq!(slug("Casa", &[pid("casa")]).0, "casa-2");
    assert_eq!(slug("Casa", &[pid("casa"), pid("casa-2")]).0, "casa-3");
    let full = "a".repeat(32);
    let next = slug(&full, &[pid(&full)]);
    assert_eq!(next.0.len(), 32);
    assert!(next.0.ends_with("-2"));
    assert!(valid_profile_id(&next.0));
    let made = new_profile("Casa", "#6cabff", &[profile("casa", "Otra", "")], "Inicio")
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(made.id.0, "casa-2");
    assert_eq!(made.spaces.len(), 1);
    assert_eq!(made.spaces[0].name, "Inicio");
    assert_eq!(made.spaces[0].tabs[0].url, "about:blank");
    assert!(matches!(
        new_profile("", "#6cabff", &[], "Inicio"),
        Err(NameError::Missing)
    ));
    Ok(())
}

fn make_folders(data: &Path, id: &str) -> std::io::Result<()> {
    for sub in ["perfiles", "cef"] {
        let dir = data.join(sub).join(id);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("f"), "x")?;
    }
    Ok(())
}

#[test]
fn deleting_removes_both_folders_and_the_entries() -> Out {
    let data = temp_dir();
    save(&data, vec![profile("a", "A", ""), profile("b", "B", "")])?;
    make_folders(&data, "a")?;
    make_folders(&data, "b")?;
    let layout = berilo_core::SidebarLayout {
        mode: berilo_core::SidebarMode::Full,
        width: 276,
        back: berilo_core::SidebarMode::Full,
    };
    for id in ["a", "b"] {
        let w = session_io::window_of(&profile(id, id, ""), SpaceId(1), None, layout);
        session_io::update(&data, |s| s.windows.push(w))?;
    }
    delete(&data, &pid("a"), &[])?;
    assert!(!data.join("perfiles/a").exists() && !data.join("cef/a").exists());
    assert!(data.join("perfiles/b").exists() && data.join("cef/b").exists());
    let left = session_io::load(&data).ok_or("no session")?;
    assert_eq!(left.profiles.len(), 1);
    assert_eq!(left.profiles[0].id, pid("b"));
    assert_eq!(left.windows.len(), 1);
    assert!(matches!(
        delete(&data, &pid("a"), &[]),
        Err(DeleteError::Unknown)
    ));
    let _ = std::fs::remove_dir_all(&data);
    Ok(())
}

#[test]
fn deleting_an_open_profile_is_refused() -> Out {
    let data = temp_dir();
    save(&data, vec![profile("a", "A", "")])?;
    make_folders(&data, "a")?;
    assert!(matches!(
        delete(&data, &pid("a"), &[pid("a")]),
        Err(DeleteError::Open)
    ));
    assert!(data.join("perfiles/a").exists());
    assert_eq!(list(&data).len(), 1);
    let _ = std::fs::remove_dir_all(&data);
    Ok(())
}

#[test]
fn deleting_never_leaves_the_data_dir() -> Out {
    let data = temp_dir();
    save(&data, vec![profile("a", "A", "")])?;
    assert!(matches!(
        delete(&data, &pid("../x"), &[]),
        Err(DeleteError::BadId)
    ));
    assert!(matches!(
        delete(&data, &pid(""), &[]),
        Err(DeleteError::BadId)
    ));
    let outside = temp_dir();
    std::fs::create_dir_all(&outside)?;
    std::fs::write(outside.join("keep"), "x")?;
    std::fs::create_dir_all(data.join("perfiles"))?;
    std::os::unix::fs::symlink(&outside, data.join("perfiles/a"))?;
    delete(&data, &pid("a"), &[])?;
    assert!(std::fs::symlink_metadata(data.join("perfiles/a")).is_err());
    assert!(outside.join("keep").exists());
    let _ = std::fs::remove_dir_all(&data);
    let _ = std::fs::remove_dir_all(&outside);
    Ok(())
}
