//! Layer tests: when it leaves, what its presses ask, and that only one
//! lives. Temporary folders and fake activity; no compositor.

use std::{
    collections::BTreeMap, collections::BTreeSet, ffi::OsString, fs, path::PathBuf, sync::Arc,
    time::Duration,
};

use pirita_console::ConsoleAction;
use pirita_core::{
    store, Activity, ActivitySource, Bottle, BottleFile, Edit, Home, ListSection, Live, NoActivity,
    Program, ProgramId, RunnerId, Setting,
};
use pirita_io::{
    library::{Entry, Library},
    paths::Dirs,
};

use super::{claim, is_up, leaves, write, Effect, Over};
use crate::run::state::Ask;

fn id(text: &str) -> ProgramId {
    ProgramId(text.to_owned())
}

fn activity(live: &[(&str, Live)]) -> Activity {
    let live = live.iter().map(|(name, live)| (id(name), *live)).collect();
    Activity::new(BTreeMap::new(), live)
}

fn file_program(name: &str) -> Program {
    Program {
        id: id(name),
        name: name.to_owned(),
        exe: PathBuf::from(format!("/games/{name}.exe")),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: Home::Loose,
        settings: Default::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }
}

#[test]
fn the_layer_leaves_when_its_game_runs_or_ends() {
    let own = id("a");
    let paused = activity(&[("a", Live::Paused)]);
    assert!(!leaves(&own, &BTreeSet::new(), &paused));
    assert!(leaves(
        &own,
        &BTreeSet::new(),
        &activity(&[("a", Live::Running)])
    ));
    // Ended, or its watcher died: nothing marks it any more.
    assert!(leaves(&own, &BTreeSet::new(), &activity(&[])));
    // Another game started from the layer: it goes once that one runs.
    let other = id("b");
    assert!(!leaves(&own, &BTreeSet::from([other.clone()]), &paused));
    let both = activity(&[("a", Live::Paused), ("b", Live::Running)]);
    assert!(leaves(&own, &BTreeSet::from([other.clone()]), &both));
    // A game running that the layer did not start leaves it up.
    assert!(!leaves(&own, &BTreeSet::new(), &both));
}

#[test]
fn back_resumes_the_game_it_covers() {
    let mut over = Over::new(id("a"), Arc::new(NoActivity), OsString::new());
    assert_eq!(
        over.effect(Some(ConsoleAction::KeepPlaying)),
        Effect::Resume(id("a"))
    );
    assert_eq!(
        over.effect(Some(ConsoleAction::CloseGame(id("a")))),
        Effect::Ask(id("a"), Ask::Close)
    );
    assert_eq!(
        over.effect(Some(ConsoleAction::Play(id("b")))),
        Effect::Play(id("b"))
    );
}

/// Gives one read of the activity to a layer.
struct Once(Activity);

impl ActivitySource for Once {
    fn read(&self) -> Activity {
        self.0.clone()
    }

    fn live(&self) -> BTreeMap<ProgramId, Live> {
        self.0.live().clone()
    }

    fn is_paused(&self, id: &ProgramId) -> bool {
        self.0.live_of(id) == Some(Live::Paused)
    }
}

#[test]
fn a_second_cancel_leaves_the_layer() {
    let starting = activity(&[("a", Live::Paused), ("b", Live::Starting)]);
    let source = Arc::new(Once(starting.clone()));
    let mut over = Over::new(id("a"), source, OsString::new());
    over.take_activity(starting);
    let close = || Some(ConsoleAction::CloseGame(id("b")));
    assert_eq!(over.effect(close()), Effect::Ask(id("b"), Ask::Close));
    assert_eq!(over.effect(close()), Effect::Resume(id("a")));
    // Started again, one cancel is one cancel.
    over.effect(Some(ConsoleAction::Play(id("b"))));
    assert_eq!(over.effect(close()), Effect::Ask(id("b"), Ask::Close));
}

#[test]
fn a_leaving_layer_lets_go_of_input_and_lock() -> std::io::Result<()> {
    let scratch = Scratch::new("retire")?;
    let mut over = Over::new(id("a"), Arc::new(NoActivity), OsString::new());
    over.lock = claim(&scratch.0, Duration::ZERO)?;
    over.shown = true;
    over.retire();
    assert!(!over.shown && over.leaving);
    assert!(!is_up(&scratch.0));
    Ok(())
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> std::io::Result<Scratch> {
        let dir = std::env::temp_dir().join(format!("pirita-over-{label}-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_second_layer_does_not_start() -> std::io::Result<()> {
    let scratch = Scratch::new("lock")?;
    let first = claim(&scratch.0, Duration::ZERO)?;
    assert!(first.is_some());
    assert!(claim(&scratch.0, Duration::from_millis(80))?.is_none());
    assert!(is_up(&scratch.0));
    drop(first);
    assert!(!is_up(&scratch.0));
    assert!(claim(&scratch.0, Duration::ZERO)?.is_some());
    Ok(())
}

#[test]
fn picking_a_runner_saves_the_environment() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("runner")?;
    let manifest = scratch.0.join("pirita.toml");
    let mut file = BottleFile::new(Bottle::new("Games"));
    let mut program = file_program("a");
    program.home = Home::Bottle(file.bottle.slug.clone());
    file.programs = vec![program];
    store::save(&manifest, &file)?;
    let wine = RunnerId("wine-b".to_owned());
    write(&manifest, &id("a"), Edit::Runner(wine.clone()))?;
    let saved = store::load(&manifest)?;
    assert_eq!(saved.programs[0].settings.runner, Setting::Own(wine));
    Ok(())
}

#[test]
fn the_layer_menu_opens_by_the_menu_key_and_shift_f10() {
    let keys: Vec<(u32, bool)> = super::shortcuts()
        .iter()
        .map(|s| (s.keysym, s.shift))
        .collect();
    assert_eq!(keys, [(0xff67, false), (0xffc7, true)]);
}

#[test]
fn choices_of_the_layer_are_written_in_order() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("queue")?;
    let dirs = Dirs::under(&scratch.0.join("data"), &scratch.0.join("state"));
    let dir = scratch.0.join("games");
    fs::create_dir_all(&dir)?;
    let manifest = dir.join("pirita.toml");
    let mut file = BottleFile::new(Bottle::new("Games"));
    let mut program = file_program("a");
    program.home = Home::Bottle(file.bottle.slug.clone());
    file.programs = vec![program];
    store::save(&manifest, &file)?;
    let mut over = Over::new(id("a"), Arc::new(NoActivity), OsString::new());
    let (sender, receiver) = std::sync::mpsc::channel::<super::Msg>();
    over.posts.connect_with(move || {
        let sender = sender.clone();
        Box::new(move |message| sender.send(message).is_ok())
    });
    over.dirs = Some(dirs);
    over.library = Library {
        entries: vec![Entry { dir, file }],
    };
    over.save(&id("a"), Edit::Hidden(ListSection::Console, true));
    over.save(&id("a"), Edit::Rename("Dos".to_owned()));
    for _ in 0..2 {
        let saved = receiver.recv_timeout(Duration::from_secs(10))?;
        assert!(matches!(saved, super::Msg::Saved(_)));
    }
    assert_eq!(over.pending, 2);
    let saved = store::load(&manifest)?;
    assert_eq!(saved.programs[0].hidden_in, [ListSection::Console].into());
    assert_eq!(saved.programs[0].name, "Dos");
    Ok(())
}

#[test]
fn hiding_from_the_layer_is_asked_of_the_folders() {
    let mut over = Over::new(id("a"), Arc::new(NoActivity), OsString::new());
    for hidden in [true, false] {
        assert_eq!(
            over.effect(Some(ConsoleAction::SetHidden(id("b"), hidden))),
            Effect::Hide(id("b"), hidden)
        );
    }
}
