//! Actions on recording sinks, and real children for commands (no shell,
//! deadline). No input device or compositor is touched.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use turmalina_core::{Action, Argv, Chord, KeyName, NiriAction};

use super::command::Runner;
use super::input::tests::Recorded;
use super::niri::Niri;
use super::Actor;
use crate::discover::hidraw::tests::Tree;
use crate::lock::LockOk;

#[derive(Clone, Default)]
pub(crate) struct NiriLog(pub(crate) Arc<Mutex<Vec<NiriAction>>>);

impl Niri for NiriLog {
    fn run(&self, action: NiriAction) -> Result<(), String> {
        self.0.lock_ok().push(action);
        Ok(())
    }
}

/// An actor whose keys and niri actions are recorded.
pub(crate) fn recording() -> (Actor, Recorded, NiriLog) {
    let keys = Recorded::default();
    let niri = NiriLog::default();
    let actor = Actor {
        keys: Box::new(keys.clone()),
        niri: Box::new(niri.clone()),
        runner: Runner::new(Duration::from_secs(1)),
        app_dirs: Vec::new(),
    };
    (actor, keys, niri)
}

fn wait_for_no_children(runner: &Runner, within: Duration) -> bool {
    let end = Instant::now() + within;
    while Instant::now() < end {
        if runner.alive() == 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn chord_presses_in_order_and_releases_in_reverse() {
    let (actor, keys, _) = recording();
    let names = ["ctrl_left", "alt_left", "t"];
    let chord: Vec<KeyName> = names.iter().filter_map(|n| KeyName::from_name(n)).collect();
    assert_eq!(chord.len(), 3);
    let codes: Vec<u16> = chord.iter().map(|k| k.code()).collect();
    let chord = Chord::new(chord).unwrap_or_else(|_| panic!("chord"));
    assert_eq!(actor.run(&Action::Keys(chord)), None);
    let seen = keys.0.lock_ok().clone();
    let expected = vec![
        (codes[0], 1),
        (codes[1], 1),
        (codes[2], 1),
        (codes[2], 0),
        (codes[1], 0),
        (codes[0], 0),
    ];
    assert_eq!(seen, expected);
}

#[test]
fn command_never_reaches_a_shell() {
    let tree = Tree::new("argv");
    let target = format!("{}/x;y", tree.0.display());
    let runner = Runner::new(Duration::from_secs(5));
    let argv = Argv::new(vec!["touch".into(), target]).unwrap_or_else(|_| panic!("argv"));
    runner
        .command(argv.args())
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(wait_for_no_children(&runner, Duration::from_secs(5)));
    assert!(tree.0.join("x;y").exists(), "the argument arrived whole");
    assert!(!tree.0.join("x").exists(), "nothing split it");
}

#[test]
fn command_is_killed_after_its_timeout() {
    let runner = Runner::new(Duration::from_millis(200));
    let started = Instant::now();
    runner
        .command(&["sleep".into(), "30".into()])
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(runner.alive(), 1);
    assert!(wait_for_no_children(&runner, Duration::from_secs(3)));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn an_open_app_does_not_count_toward_the_command_cap() {
    let runner = Runner::new(Duration::from_secs(10));
    runner
        .app(&["sleep".into(), "1".into()], None)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(runner.alive(), 0);
}
