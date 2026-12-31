//! Sending a launch's windows to a monitor, against a fake niri socket.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::mpsc;
use std::thread;

use super::*;
use crate::watch::output::FirstWindow;

const WORKSPACES: &str =
    r#"{"Ok":{"Workspaces":[{"id":1,"output":"DP-1"},{"id":2,"output":"DP-2"}]}}"#;

/// A niri that shows `windows[n]` on the n-th ask (the last one from then on)
/// and records the actions it is sent.
struct Niri {
    root: PathBuf,
    actions: mpsc::Receiver<String>,
}

impl Niri {
    fn new(label: &str, windows: &[&str]) -> std::io::Result<Niri> {
        let root =
            std::env::temp_dir().join(format!("pirita-place-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("90"))?;
        std::fs::write(root.join("90/comm"), "xwayland-satell\n")?;
        let listener = UnixListener::bind(root.join("niri"))?;
        let mut windows: Vec<String> = windows.iter().map(|w| (*w).to_owned()).collect();
        let (send, actions) = mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut request = String::new();
                if BufReader::new(&stream).read_line(&mut request).is_err() {
                    continue;
                }
                let reply = match request.trim_end() {
                    r#""Windows""# if windows.len() > 1 => windows.remove(0),
                    r#""Windows""# => windows.first().cloned().unwrap_or_default(),
                    r#""Workspaces""# => WORKSPACES.to_owned(),
                    action => {
                        let _ = send.send(action.to_owned());
                        r#"{"Ok":"Handled"}"#.to_owned()
                    }
                };
                let _ = writeln!(&stream, "{reply}");
            }
        });
        Ok(Niri { root, actions })
    }

    fn placement(&self, output: &str, now: Instant) -> Option<Placement> {
        FirstWindow::over(Some(&self.root.join("niri")), &self.root)
            .send_to(Some(output.to_owned()))
            .placement(now)
    }

    fn moved(&self) -> Vec<String> {
        self.actions.try_iter().collect()
    }
}

impl Drop for Niri {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn windows(list: &str) -> String {
    format!(r#"{{"Ok":{{"Windows":[{list}]}}}}"#)
}

fn sent(id: u64) -> String {
    format!(r#"{{"Action":{{"MoveWindowToMonitor":{{"id":{id},"output":"DP-2"}}}}}}"#)
}

#[test]
fn each_new_window_of_the_launch_is_moved_once() -> std::io::Result<()> {
    let launcher = r#"{"id":2,"pid":42,"workspace_id":1}"#;
    let game = r#"{"id":3,"pid":43,"workspace_id":1}"#;
    let old = r#"{"id":1,"pid":42,"workspace_id":1}"#;
    let stranger = r#"{"id":4,"pid":7,"workspace_id":1}"#;
    let niri = Niri::new(
        "once",
        &[
            &windows(old),
            &windows(&format!("{old},{launcher},{stranger}")),
            // The person took the launcher back; the game opened.
            &windows(&format!("{old},{launcher},{game},{stranger}")),
        ],
    )?;
    let start = Instant::now();
    let Some(mut place) = niri.placement("DP-2", start) else {
        return Err(std::io::Error::other("no placement"));
    };
    for tick in 0..4 {
        place.step(&[42, 43], start + EVERY * tick);
    }
    assert_eq!(niri.moved(), [sent(2), sent(3)]);
    Ok(())
}

#[test]
fn a_window_already_there_is_left_and_never_fetched_back() -> std::io::Result<()> {
    let there = r#"{"id":2,"pid":42,"workspace_id":2}"#;
    let gone = r#"{"id":2,"pid":42,"workspace_id":1}"#;
    let niri = Niri::new("there", &[&windows(""), &windows(there), &windows(gone)])?;
    let start = Instant::now();
    let Some(mut place) = niri.placement("DP-2", start) else {
        return Err(std::io::Error::other("no placement"));
    };
    for tick in 0..3 {
        place.step(&[42], start + EVERY * tick);
    }
    assert_eq!(niri.moved(), Vec::<String>::new());
    Ok(())
}

#[test]
fn an_output_that_is_not_connected_moves_nothing() -> std::io::Result<()> {
    let game = r#"{"id":2,"pid":42,"workspace_id":1}"#;
    let niri = Niri::new("unplugged", &[&windows(""), &windows(game)])?;
    let start = Instant::now();
    let Some(mut place) = niri.placement("HDMI-A-9", start) else {
        return Err(std::io::Error::other("no placement"));
    };
    place.step(&[42], start);
    assert_eq!(niri.moved(), Vec::<String>::new());
    Ok(())
}

/// A process of the fake table: its name, command line and environment.
fn process(niri: &Niri, pid: u32, comm: &str, line: &str, environ: &str) -> std::io::Result<()> {
    let dir = niri.root.join(pid.to_string());
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("comm"), comm)?;
    std::fs::write(dir.join("cmdline"), line)?;
    std::fs::write(dir.join("environ"), environ)
}

fn x11(id: u64, app: &str) -> String {
    format!(r#"{{"id":{id},"pid":90,"app_id":"{app}","workspace_id":1}}"#)
}

/// Runs a placement of `pids` on the windows `list` at `after` its start.
fn placed(niri: &Niri, native: bool, pids: &[u32], after: Duration) -> Vec<String> {
    let start = Instant::now();
    let mut seen =
        FirstWindow::over(Some(&niri.root.join("niri")), &niri.root).send_to(Some("DP-2".into()));
    if native {
        seen = seen.native();
    }
    if let Some(mut place) = seen.placement(start) {
        place.step(pids, start + after);
    }
    niri.moved()
}

#[test]
fn x11_windows_of_wine_must_name_a_program_of_the_launch() -> std::io::Result<()> {
    let list = [
        x11(2, "other.exe"),
        x11(3, "steam_app_620"),
        x11(4, "game.exe"),
    ];
    let niri = Niri::new("x11", &[&windows(""), &windows(&list.join(","))])?;
    process(&niri, 42, "game.exe", "C:\\Games\\Game.exe\0-w\0", "")?;
    assert_eq!(placed(&niri, false, &[42], Duration::ZERO), [sent(4)]);
    Ok(())
}

#[test]
fn a_steam_game_opening_meanwhile_is_left_unless_the_launch_runs_under_its_id(
) -> std::io::Result<()> {
    let list = windows(&x11(2, "steam_app_620"));
    let niri = Niri::new("steam", &[&windows(""), &list])?;
    process(&niri, 42, "game.exe", "game.exe\0", "SteamAppId=62\0")?;
    assert_eq!(
        placed(&niri, false, &[42], Duration::ZERO),
        Vec::<String>::new()
    );

    let niri = Niri::new("steam-own", &[&windows(""), &list])?;
    process(
        &niri,
        42,
        "game.exe",
        "game.exe\0",
        "A=1\0SteamGameId=620\0",
    )?;
    assert_eq!(placed(&niri, false, &[42], Duration::ZERO), [sent(2)]);
    Ok(())
}

#[test]
fn with_two_launches_up_neither_takes_the_others_windows() -> std::io::Result<()> {
    let list = [
        x11(2, "steam_proton"),
        x11(3, "second.exe"),
        x11(4, "first.exe"),
    ];
    let all = windows(&list.join(","));
    let niri = Niri::new("two", &[&windows(""), &all])?;
    process(&niri, 42, "first.exe", "first.exe\0", "")?;
    process(&niri, 43, "wineserver", "wineserver\0", "")?;
    process(&niri, 52, "second.exe", "second.exe\0", "")?;
    process(&niri, 53, "wineserver", "wineserver\0", "")?;
    assert_eq!(placed(&niri, false, &[42, 43], Duration::ZERO), [sent(4)]);

    // Alone, a window that names no program is the launch's.
    let niri = Niri::new("alone", &[&windows(""), &all])?;
    process(&niri, 42, "first.exe", "first.exe\0", "")?;
    process(&niri, 43, "wineserver", "wineserver\0", "")?;
    assert_eq!(
        placed(&niri, false, &[42, 43], Duration::ZERO),
        [sent(2), sent(4)]
    );
    Ok(())
}

#[test]
fn a_native_game_takes_what_it_names_or_the_first_unknown_app() -> std::io::Result<()> {
    let old = x11(1, "Gimp");
    let list = [
        old.clone(),
        x11(2, "gimp"),
        x11(3, "other.exe"),
        x11(4, "Engine"),
        x11(5, "chat"),
        x11(6, "game.x86_64"),
        x11(7, "engine"),
    ];
    let all = windows(&list.join(","));
    let niri = Niri::new("native", &[&windows(&old), &all])?;
    process(&niri, 42, "game.x86_64", "/games/Game.x86_64\0", "")?;
    assert_eq!(
        placed(&niri, true, &[42], Duration::ZERO),
        [sent(4), sent(6), sent(7)]
    );

    // Past the opening only a name it runs counts.
    let niri = Niri::new("native-late", &[&windows(&old), &all])?;
    process(&niri, 42, "game.x86_64", "/games/Game.x86_64\0", "")?;
    assert_eq!(placed(&niri, true, &[42], OPENING), [sent(6)]);
    Ok(())
}

#[test]
fn a_window_is_judged_only_while_new_and_less_often_later() -> std::io::Result<()> {
    let game = r#"{"id":2,"pid":42,"workspace_id":1}"#;
    let niri = Niri::new("judged", &[&windows(""), &windows(game)])?;
    let start = Instant::now();
    let Some(mut place) = niri.placement("DP-2", start) else {
        return Err(std::io::Error::other("no placement"));
    };
    place.step(&[7], start);
    place.step(&[42], start + JUDGED);
    assert_eq!(niri.moved(), Vec::<String>::new());
    place.step(&[42], start + OPENING);
    assert_eq!(place.next, start + OPENING + EVERY_LATER);
    Ok(())
}

#[test]
fn without_niri_or_a_chosen_output_there_is_nothing_to_place() -> std::io::Result<()> {
    let niri = Niri::new("none", &[&windows("")])?;
    let now = Instant::now();
    let no_niri = FirstWindow::over(None, &niri.root).send_to(Some("DP-1".into()));
    assert!(no_niri.placement(now).is_none());
    let unset = FirstWindow::over(Some(&niri.root.join("niri")), &niri.root);
    assert!(unset.placement(now).is_none());
    Ok(())
}

#[test]
fn outputs_are_listed_by_connector_without_the_disabled_or_hostile() -> std::io::Result<()> {
    let root = std::env::temp_dir().join(format!("pirita-outputs-{}", std::process::id()));
    let _ = std::fs::remove_file(&root);
    let listener = UnixListener::bind(&root)?;
    let long = "M".repeat(200);
    let listed = format!(
        r#"{{"Ok":{{"Outputs":{{"HDMI-A-1":{{"model":"{long}","logical":{{}}}},"DP-1":{{"model":"LG ULTRAGEAR+","logical":{{}}}},"DP-3":{{"model":"Off","logical":null}},"bad name":{{"model":"x","logical":{{}}}}}}}}}}"#
    );
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept()?;
        BufReader::new(&stream).read_line(&mut String::new())?;
        writeln!(&stream, "{listed}")
    });
    let screens = outputs_over(&root).unwrap_or_default();
    server.join().unwrap_or(Ok(()))?;
    let names: Vec<&str> = screens.iter().map(|s| s.connector.as_str()).collect();
    assert_eq!(names, ["DP-1", "HDMI-A-1"]);
    assert_eq!(screens[0].model, "LG ULTRAGEAR+");
    assert_eq!(screens[1].model.len(), MAX_MODEL);
    std::fs::remove_file(root)
}
