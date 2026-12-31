//! Bottle page edits: every field, what a program keeps of its own, removal.

use std::path::PathBuf;

use pirita_core::{
    apply_bottle_edit, apply_edit, Activity, Bottle, BottleEdit, BottleFile, BottleSlug,
    ControllerMode, Edit, Field, Home, ListSection, Listing, Live, Program, ProgramId, RunnerId,
    Setting, Sync, Table, Version, PROGRAM_NAME_MAX,
};

fn program(id: &str, name: &str, home: Home) -> Program {
    Program {
        id: ProgramId(id.to_owned()),
        name: name.to_owned(),
        exe: PathBuf::from(format!("/games/{name}/{name}.exe")),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home,
        settings: Default::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }
}

fn bottle_file(name: &str, programs: Vec<Program>) -> BottleFile {
    let mut bottle = Bottle::new(name);
    bottle.base.runner = RunnerId("proton-cachyos".to_owned());
    bottle.base.mangohud = true;
    let mut file = BottleFile::new(bottle);
    file.programs = programs;
    file
}

fn folder(path: &str, writable: bool) -> pirita_core::Folder {
    pirita_core::Folder {
        path: PathBuf::from(path),
        writable,
    }
}

#[test]
fn every_field_edits_the_bottle() {
    for field in Field::ALL {
        let edit = match field {
            Field::Runner => Edit::Runner(RunnerId("other".to_owned())),
            Field::Output => Edit::Output(Some("DP-2".to_owned())),
            Field::Dxvk => Edit::Dxvk(Some(Version("dxvk-2".to_owned()))),
            Field::Vkd3d => Edit::Vkd3d(Some(Version("vkd3d-2".to_owned()))),
            Field::FrameRateLimit => Edit::FrameLimit(60),
            Field::FsrSharpness => Edit::FsrSharpness(5),
            Field::Sync => Edit::Sync(Sync::Ntsync),
            Field::Controller => Edit::Controller(ControllerMode::Xbox),
            Field::Gamescope => Edit::Gamescope(true),
            Field::VirtualDesktop => Edit::VirtualDesktop(true),
            Field::PreScript => Edit::PreScript(Some("/s/a.sh".into())),
            Field::PostScript => Edit::PostScript(Some("/s/b.sh".into())),
            // These start on in the fixture.
            Field::Isolate | Field::Network | Field::Mangohud => Edit::Toggle(*field, false),
            _ => Edit::Toggle(*field, true),
        };
        let mut file = bottle_file("Juegos", vec![]);
        let before = file.bottle.base.clone();
        apply_bottle_edit(&mut file, BottleEdit::Set(edit));
        assert_ne!(file.bottle.base, before, "{field:?}");
    }
}

#[test]
fn a_program_with_its_own_value_keeps_it() {
    let mut file = bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose)]);
    file.programs[0].settings.frame_rate_limit = Setting::Own(30);
    apply_bottle_edit(&mut file, BottleEdit::Set(Edit::FrameLimit(60)));
    let now = pirita_core::resolve(&file.bottle.base, &file.programs[0].settings);
    assert_eq!(now.frame_rate_limit, 30);
}

#[test]
fn removing_leaves_the_others() {
    let mut file = bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose)]);
    for name in ["A", "B"] {
        let set = Edit::SetEntry(Table::Env, name.to_owned(), "1".to_owned());
        apply_bottle_edit(&mut file, BottleEdit::Set(set));
    }
    let id = ProgramId("p1".to_owned());
    apply_edit(
        &mut file,
        &id,
        Edit::SetEntry(Table::Env, "A".to_owned(), "2".to_owned()),
    );
    let remove = Edit::RemoveEntry(Table::Env, "A".to_owned());
    apply_bottle_edit(&mut file, BottleEdit::Set(remove));
    assert_eq!(file.bottle.base.env.keys().collect::<Vec<_>>(), ["B"]);
    assert_eq!(
        file.programs[0].settings.env["A"], "2",
        "the program keeps its own"
    );
}

#[test]
fn a_program_is_renamed_and_an_empty_name_is_ignored() {
    let id = ProgramId("a".to_owned());
    let mut file = bottle_file("Juegos", vec![program("a", "Uno", Home::Loose)]);
    let name = |file: &BottleFile| file.programs[0].name.clone();
    assert!(apply_edit(
        &mut file,
        &id,
        Edit::Rename("  Dos  ".to_owned())
    ));
    assert_eq!(name(&file), "Dos");
    for empty in ["", " \t "] {
        apply_edit(&mut file, &id, Edit::Rename(empty.to_owned()));
        assert_eq!(name(&file), "Dos");
    }
    apply_edit(
        &mut file,
        &id,
        Edit::Rename("x".repeat(PROGRAM_NAME_MAX + 9)),
    );
    assert_eq!(name(&file).chars().count(), PROGRAM_NAME_MAX);
}

#[test]
fn a_program_hides_in_one_section_and_stays_in_the_others() {
    let id = ProgramId("a".to_owned());
    for section in ListSection::ALL {
        let mut file = bottle_file("Juegos", vec![program("a", "Uno", Home::Loose)]);
        assert!(apply_edit(&mut file, &id, Edit::Hidden(section, true)));
        let still = Activity::default();
        for other in ListSection::ALL {
            let hidden = other == section;
            let program = &file.programs[0];
            assert_eq!(still.lists(program, other, Listing::Visible), !hidden);
            assert_eq!(still.lists(program, other, Listing::Hidden), hidden);
            assert_eq!(still.all_hidden([program], other), hidden.then_some(1));
        }
        for state in [Live::Starting, Live::Running, Live::Paused] {
            let live = Activity::new(Default::default(), [(id.clone(), state)].into());
            assert!(live.lists(&file.programs[0], section, Listing::Visible));
            assert_eq!(live.all_hidden(&file.programs, section), None);
        }
        apply_edit(&mut file, &id, Edit::Hidden(section, false));
        assert!(file.programs[0].hidden_in.is_empty());
    }
    assert_eq!(
        Activity::default().all_hidden(std::iter::empty(), ListSection::Own),
        None
    );
}

#[test]
fn back_to_isolated_clears_own() {
    let p = program("el2", "El2", Home::Bottle(BottleSlug::from_name("juegos")));
    let mut file = bottle_file("Juegos", vec![p.clone()]);
    file.programs[0].settings.isolate = Setting::Own(false);
    assert!(apply_edit(&mut file, &p.id, Edit::BackToIsolated));
    assert_eq!(file.programs[0].settings.isolate, Setting::Inherit);

    // The bottle itself is off: the program must say yes on its own.
    file.bottle.base.isolate = false;
    assert!(apply_edit(&mut file, &p.id, Edit::BackToIsolated));
    assert_eq!(file.programs[0].settings.isolate, Setting::Own(true));

    // Toggling writes an own value; reset gives it back.
    assert!(apply_edit(
        &mut file,
        &p.id,
        Edit::Toggle(Field::Network, false)
    ));
    assert_eq!(file.programs[0].settings.network, Setting::Own(false));
    assert!(apply_edit(&mut file, &p.id, Edit::Reset(Field::Network)));
    assert_eq!(file.programs[0].settings.network, Setting::Inherit);
    assert!(apply_edit(
        &mut file,
        &p.id,
        Edit::Folders(vec![folder("/mnt/a", true)])
    ));
    assert_eq!(
        file.programs[0].settings.folders,
        vec![folder("/mnt/a", true)]
    );
}
