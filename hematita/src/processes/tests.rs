//! Procesos: the table's filter, sort, cursor and signals, driven with
//! scripted listings and the fake actions (no `/proc`, no signal), plus one
//! test against the real gate with a child process of its own whose start time
//! is wrong on purpose.

use std::{
    collections::HashMap,
    process::{Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

use celestina_paint::Theme;
use celestina_ui::{FieldId, KeyMods, ListKey, UiEvent, View, ViewKind};
use hematita_core::process_view::SortField;
use hematita_engine::{
    sampler::{Application, ProcessReading, ProcessSnapshot, Section, Snapshot},
    signal::{Signal, SignalOutcome},
};

use super::table::{cancel_key, Handled, Table, DEBOUNCE};
use crate::{
    actions::{Actions, Recorder, Request},
    copy,
    fake::{Mode, Script},
    worker::Workers,
};

pub(crate) const OWN: u32 = 1000;

pub(crate) fn reading(
    pid: u32,
    name: &str,
    uid: u32,
    cpu: f32,
    application: Option<&str>,
) -> ProcessReading {
    ProcessReading {
        pid,
        start_ticks: 100 + u64::from(pid),
        name: name.to_owned(),
        uid,
        cpu_percent: Some(cpu),
        memory_kib: 1000 + u64::from(pid),
        io_rate: (uid == OWN).then_some([10.0, 20.0]),
        application: application.map(str::to_owned),
    }
}

pub(crate) fn listing(readings: Vec<ProcessReading>) -> ProcessSnapshot {
    let users: HashMap<u32, String> =
        HashMap::from([(0, "root".to_owned()), (OWN, "toni".to_owned())]);
    let applications: HashMap<String, Application> = HashMap::from([
        (
            "firefox".to_owned(),
            Application {
                name: "Firefox".to_owned(),
                icon: "firefox".to_owned(),
            },
        ),
        (
            "bare".to_owned(),
            Application {
                name: "Sin icono".to_owned(),
                icon: String::new(),
            },
        ),
    ]);
    ProcessSnapshot {
        own_uid: OWN,
        readings,
        users: Arc::new(users),
        applications: Arc::new(applications),
    }
}

/// A snapshot of the scripted machine whose process list is `listing`.
pub(crate) fn snapshot(listing: ProcessSnapshot, generation: u64) -> Arc<Snapshot> {
    let mut snapshot = Script::new().next_snapshot();
    snapshot.generation = generation;
    snapshot.processes = Some(Section::Available(listing));
    Arc::new(snapshot)
}

pub(crate) fn no_text(_: FieldId) -> Option<String> {
    None
}

pub(crate) fn click(table: &mut Table, key: celestina_ui::Key) -> Handled {
    table.handle_event(&UiEvent::Click(key), &no_text)
}

/// A click on the node `pick` names.
pub(crate) fn tap(table: &mut Table, pick: impl FnOnce(&Table) -> celestina_ui::Key) -> Handled {
    let key = pick(table);
    click(table, key)
}

pub(crate) fn press(table: &mut Table, key: ListKey) -> Handled {
    table.handle_event(
        &UiEvent::Key(table.list_key(), key, KeyMods::default()),
        &no_text,
    )
}

fn fake_table() -> (Table, Recorder) {
    let actions = Actions::of(Mode::Fake);
    let recorder = match &actions {
        Actions::Fake(recorder) => recorder.clone(),
        Actions::Real => Recorder::default(),
    };
    (Table::processes(actions, Workers::new()), recorder)
}

fn machine() -> Vec<ProcessReading> {
    vec![
        reading(2000, "firefox", OWN, 30.0, Some("firefox")),
        reading(2001, "cargo", OWN, 50.0, None),
        reading(2002, "kitty", OWN, 1.0, None),
        reading(2003, "bluetoothd", 0, 0.5, None),
    ]
}

fn loaded() -> (Table, Recorder) {
    let (mut table, recorder) = fake_table();
    table.snapshot(&snapshot(listing(machine()), 1));
    (table, recorder)
}

#[test]
fn typing_filters_after_150_ms() {
    let (mut table, _) = loaded();
    assert_eq!(table.counts(), (4, 4));
    let t0 = Instant::now();
    table.typed("kit", t0);
    assert!(!table.settle(t0 + DEBOUNCE - Duration::from_millis(1)));
    assert_eq!(
        table.counts(),
        (4, 4),
        "nothing filters before the wait ends"
    );
    // Another key restarts the wait.
    table.typed("kitt", t0 + Duration::from_millis(100));
    assert!(!table.settle(t0 + Duration::from_millis(200)));
    assert!(table.settle(t0 + Duration::from_millis(251)));
    assert_eq!(table.counts(), (1, 4));
    assert_eq!(table.shown_pids(), [2002]);
    // Return filters at once.
    table.typed("firefox", Instant::now());
    let handled = table.handle_event(&UiEvent::Activate(table.search_key()), &no_text);
    assert_eq!(handled, Handled::Yes);
    assert_eq!(table.shown_pids(), [2000]);
    assert_eq!(copy::process_count(1, 4), "1 de 4 procesos");
}

#[test]
fn a_header_click_sorts_and_a_second_reverses() {
    let (mut table, _) = loaded();
    // The table opens sorted by CPU, largest first.
    assert_eq!(table.sorted_by(), (SortField::Cpu, false));
    assert_eq!(table.shown_pids(), [2001, 2000, 2002, 2003]);
    // Name reads from the top.
    tap(&mut table, |t| t.header_key(0));
    assert_eq!(table.sorted_by(), (SortField::Name, true));
    assert_eq!(table.shown_pids(), [2003, 2001, 2000, 2002]);
    tap(&mut table, |t| t.header_key(0));
    assert_eq!(table.sorted_by(), (SortField::Name, false));
    assert_eq!(table.shown_pids(), [2002, 2000, 2001, 2003]);
    // Memory is asked largest first.
    tap(&mut table, |t| t.header_key(4));
    assert_eq!(table.sorted_by(), (SortField::Memory, false));
    assert_eq!(table.shown_pids(), [2003, 2002, 2001, 2000]);
}

#[test]
fn a_refresh_keeps_the_cursor_on_the_same_pid() {
    let (mut table, _) = loaded();
    press(&mut table, ListKey::Down);
    press(&mut table, ListKey::Down);
    assert_eq!(table.cursor_pid(), Some(2000));
    assert_eq!(table.selected(), Some(2000));
    // The next listing re-sorts: firefox is now the quietest and last.
    let mut next = machine();
    next[0].cpu_percent = Some(0.1);
    table.snapshot(&snapshot(listing(next), 2));
    assert_eq!(table.shown_pids().last(), Some(&2000));
    assert_eq!(table.cursor_pid(), Some(2000), "the cursor follows the PID");
    assert_eq!(table.selected(), Some(2000));
    // A snapshot with no process list changes nothing.
    let mut script = Script::new().next_snapshot();
    script.generation = 3;
    script.processes = None;
    assert!(!table.snapshot(&Arc::new(script)));
    assert_eq!(table.counts(), (4, 4));
    // The process leaves: the selection goes with it.
    let gone: Vec<ProcessReading> = machine().into_iter().skip(1).collect();
    table.snapshot(&snapshot(listing(gone), 4));
    assert_eq!(table.selected(), None);
    assert_eq!(table.cursor_pid(), None);
}

#[test]
fn a_big_list_builds_only_the_rows_in_view() {
    let (mut table, _) = fake_table();
    let many: Vec<ProcessReading> = (0..1500)
        .map(|index| reading(2000 + index, "worker", OWN, (index % 50) as f32, None))
        .collect();
    let first = Instant::now();
    table.snapshot(&snapshot(listing(many), 1));
    assert_eq!(table.entry_count(), 1500);
    let window = (1000.0, 680.0);
    let theme = Theme::dark();
    for _ in 0..40 {
        press(&mut table, ListKey::Down);
    }
    let view = table.body(&theme, window, true);
    let mut rows = 0;
    count_nodes(&view, &mut rows);
    assert!(rows < 60, "{rows} rows built out of 1500");
    assert!(rows > 5);
    assert!(first.elapsed() < Duration::from_secs(5));
    // The key held for a while: each repeat moves the cursor and the frame
    // builds again. The mean is the evidence's number (run with
    // `--nocapture`); the bound only catches a build that grew with the list.
    let started = Instant::now();
    let frames = 300;
    for _ in 0..frames {
        press(&mut table, ListKey::Down);
        let view = table.body(&theme, window, true);
        let mut built = 0;
        count_nodes(&view, &mut built);
        assert!(built < 60);
    }
    let mean = started.elapsed() / frames;
    eprintln!("held Down over 1500 rows: {mean:?} per frame (view build, dev profile)");
    assert!(mean < Duration::from_millis(100), "{mean:?} per frame");
}

/// How many nodes of `view` are process rows (their cells are 7 per row at
/// most; counting the rows' clipped boxes by their key family is not needed:
/// every row holds a text per column).
fn count_nodes(view: &View, rows: &mut usize) {
    if let ViewKind::Text { text, .. } = &view.kind {
        if text == "worker" {
            *rows += 1;
        }
    }
    for child in &view.children {
        count_nodes(child, rows);
    }
}

fn select(table: &mut Table, pid: u32) {
    let key = table.process_key(pid);
    assert_eq!(click(table, key), Handled::Focus);
    assert_eq!(table.selected(), Some(pid));
}

#[test]
fn terminar_opens_the_confirm_dialog_and_confirm_sends_terminate() {
    let (mut table, recorder) = loaded();
    // Nothing selected: the button does nothing.
    assert_eq!(tap(&mut table, |t| t.terminate_key()), Handled::No);
    select(&mut table, 2002);
    assert_eq!(tap(&mut table, |t| t.terminate_key()), Handled::Yes);
    let dialog = table.dialog().cloned();
    assert_eq!(dialog.as_ref().map(|d| d.pid), Some(2002));
    assert_eq!(dialog.map(|d| d.signal), Some(Signal::Terminate));
    assert!(
        recorder.requests().is_empty(),
        "opening the dialog sends nothing"
    );
    // Cancel closes it and still sends nothing.
    assert_eq!(click(&mut table, cancel_key()), Handled::Yes);
    assert!(table.dialog().is_none());
    assert!(recorder.requests().is_empty());
    // Terminar again, and confirm.
    tap(&mut table, |t| t.terminate_key());
    let job = table.confirm();
    assert!(table.dialog().is_none());
    let sent = job.map(|job| job.run());
    assert_eq!(
        recorder.requests(),
        [Request::Signal {
            pid: 2002,
            signal: Signal::Terminate
        }]
    );
    if let Some(sent) = sent {
        table.sent(sent);
    }
    assert_eq!(
        table.note(),
        Some((copy::signal_done(copy::TERMINATE, 2002), false))
    );
    // Matar goes through the same dialog.
    tap(&mut table, |t| t.kill_key());
    assert_eq!(table.dialog().map(|d| d.signal), Some(Signal::Kill));
}

#[test]
fn a_foreign_process_shows_the_owner_line_and_asks_through_privilege() {
    let (mut table, recorder) = loaded();
    select(&mut table, 2003);
    assert_eq!(
        table.note(),
        Some((copy::foreign_note(2003, "root"), false)),
        "the standing line names the owner"
    );
    tap(&mut table, |t| t.kill_key());
    let dialog = table.dialog().cloned();
    assert_eq!(dialog.as_ref().map(|d| d.foreign), Some(true));
    assert_eq!(dialog.map(|d| d.user), Some("root".to_owned()));
    let asked = copy::kill_body(Some("root"));
    assert!(
        asked.contains("root") && asked != copy::kill_body(None),
        "{asked}"
    );
    let job = table.confirm();
    assert!(job.is_some());
    // The line says the answer is a prompt while the worker waits.
    assert_eq!(
        table.note(),
        Some((copy::signal_waiting(copy::KILL), false))
    );
    // Denied: the line says so, as a failure.
    table.sent(super::table::Sent {
        pid: 2003,
        signal: Signal::Kill,
        outcome: SignalOutcome::Denied,
    });
    assert_eq!(table.note(), Some((copy::signal_denied(copy::KILL), true)));
    drop(job);
    assert!(recorder.requests().is_empty(), "no job ran");
}

#[test]
fn a_pid_reused_after_the_dialog_opened_is_refused() {
    let (mut table, recorder) = loaded();
    select(&mut table, 2001);
    tap(&mut table, |t| t.kill_key());
    assert!(table.dialog().is_some());
    // While the dialog stands, the process dies and another one takes its
    // PID: the next listing shows 2001 with another start time.
    let mut next = machine();
    next[1].start_ticks += 5_000;
    table.snapshot(&snapshot(listing(next), 2));
    assert!(
        table.dialog().is_some(),
        "the dialog stays: its question is old"
    );
    assert!(table.confirm().is_none());
    assert!(recorder.requests().is_empty(), "nothing is signalled");
    assert_eq!(
        table.note(),
        Some((copy::signal_not_the_same(copy::KILL, 2001), true))
    );
    // The same when another user's process now owns the PID.
    select(&mut table, 2002);
    tap(&mut table, |t| t.terminate_key());
    let mut next = machine();
    next[1].start_ticks += 5_000;
    next[2].uid = 0;
    table.snapshot(&snapshot(listing(next), 3));
    assert!(table.confirm().is_none());
    // And when it is gone altogether.
    select(&mut table, 2000);
    tap(&mut table, |t| t.terminate_key());
    let gone: Vec<ProcessReading> = machine().into_iter().skip(1).collect();
    table.snapshot(&snapshot(listing(gone), 4));
    assert!(table.confirm().is_none());
    assert!(recorder.requests().is_empty());
}

#[test]
fn the_real_gate_runs_again_when_the_answer_comes() {
    // The listing agrees with the dialog (so the table's own check passes),
    // but `/proc` shows another start time: the engine's gate refuses and the
    // child, which is ours, is never signalled.
    let child = Command::new("sleep")
        .arg("30")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return;
    };
    let mut table = Table::processes(Actions::of(Mode::Real), Workers::new());
    let own = std::fs::metadata("/proc/self")
        .map_or(OWN, |meta| std::os::unix::fs::MetadataExt::uid(&meta));
    let mut one = reading(child.id(), "sleep", own, 0.0, None);
    one.start_ticks = 1;
    let mut list = listing(vec![one]);
    list.own_uid = own;
    table.snapshot(&snapshot(list, 1));
    select(&mut table, child.id());
    tap(&mut table, |t| t.kill_key());
    assert!(table.confirm().is_none(), "the gate refused");
    assert_eq!(
        table.note(),
        Some((copy::signal_not_the_same(copy::KILL, child.id()), true))
    );
    assert!(matches!(child.try_wait(), Ok(None)), "the child still runs");
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn the_unreadable_list_says_why_and_keeps_the_rows() {
    let (mut table, _) = loaded();
    let mut script = Script::new().next_snapshot();
    script.generation = 2;
    script.processes = Some(Section::Unavailable(hematita_engine::sampler::Reason {
        kind: hematita_engine::sampler::ReasonKind::Unreadable,
        path: "/proc".to_owned(),
    }));
    assert!(table.snapshot(&Arc::new(script)));
    assert_eq!(table.note(), Some((copy::unreadable_list("/proc"), true)));
    assert_eq!(table.counts(), (4, 4), "the rows are the stale ones");
}

#[test]
fn sizes_and_rates_read_as_the_qt_build_does() {
    use super::table::{rate_text, size_text};
    assert_eq!(size_text(512.0), "512 B");
    assert_eq!(size_text(2048.0), "2 KiB");
    assert_eq!(size_text(8.0 * 1024.0 * 1024.0 * 1024.0 * 0.95), "7,6 GiB");
    assert_eq!(rate_text(-1.0), "—");
    assert_eq!(rate_text(0.0), "0 B/s");
}

#[test]
fn terminate_and_kill_say_why_they_are_off() {
    let (mut table, _) = loaded();
    let off = |table: &Table| {
        let view = crate::tests::surface_view((1000.0, 680.0), |cx| table.view(cx));
        (
            crate::tests::label_in(&view, table.terminate_key()),
            crate::tests::label_in(&view, table.kill_key()),
        )
    };
    let why = copy::labels::PICK_PROCESS;
    let (terminate, kill) = off(&table);
    assert_eq!(
        terminate.as_deref(),
        Some(format!("{} · {why}", copy::labels::TERMINATE).as_str())
    );
    assert_eq!(
        kill.as_deref(),
        Some(format!("{} · {why}", copy::labels::KILL).as_str())
    );
    // A row chosen: the reason goes, the names stay.
    select(&mut table, 2002);
    let (terminate, kill) = off(&table);
    assert_eq!(terminate.as_deref(), Some(copy::labels::TERMINATE));
    assert_eq!(kill.as_deref(), Some(copy::labels::KILL));
}

/// A table with the terminate dialog of a listed process open (for the
/// window's fit test).
pub(crate) fn table_asking() -> Table {
    let (mut table, _) = loaded();
    select(&mut table, 2002);
    assert_eq!(tap(&mut table, |t| t.terminate_key()), Handled::Yes);
    table
}

/// A table loaded with a few processes.
pub(crate) fn table_loaded() -> Table {
    loaded().0
}

#[test]
fn a_right_press_selects_the_process_and_offers_its_two_signals() {
    let (mut table, recorder) = loaded();
    let area = crate::marks::menu_key(table.process_key(2002));
    let items = table.context(area).unwrap_or_default();
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, [copy::labels::TERMINATE, copy::labels::KILL]);
    assert_eq!(table.selected(), Some(2002));
    assert!(table.pick(1));
    assert_eq!(table.dialog().map(|d| d.signal), Some(Signal::Kill));
    assert!(recorder.requests().is_empty(), "the menu only asks");
}
