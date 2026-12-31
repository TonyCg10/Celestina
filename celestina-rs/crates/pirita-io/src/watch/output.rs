//! Which output (monitor) a niri window is on, and focusing a window, through
//! niri's IPC socket (`$NIRI_SOCKET`), bounded in size and time.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::place::Placement;

pub(super) const DEADLINE: Duration = Duration::from_millis(500);
/// How often and how long a window that is not yet listed is looked for.
const OWN_TRIES: u32 = 40;
const OWN_PAUSE: Duration = Duration::from_millis(100);
/// The longest reply read, in bytes.
const MAX_REPLY: u64 = 1024 * 1024;

/// The connector name of the output showing the niri window `window_id`;
/// `None` (the compositor chooses) without niri or for an unknown window.
/// Blocks up to half a second: not for a UI thread.
pub fn output_of(window_id: u64) -> Option<String> {
    let socket = std::env::var_os("NIRI_SOCKET")?;
    output_over(Path::new(&socket), window_id)
}

/// Gives the niri window `window_id` the focus; best effort, as
/// [`output_of`] blocks.
pub fn focus(window_id: u64) {
    if let Some(socket) = std::env::var_os("NIRI_SOCKET") {
        focus_over(Path::new(&socket), window_id);
    }
}

/// Gives this process's window the focus, waiting for niri to list it: niri
/// opens windows unfocused and only marks urgent an activation without a
/// serial. Blocks for seconds: not for a UI thread.
pub fn focus_own() {
    if let Some(socket) = std::env::var_os("NIRI_SOCKET") {
        let pid = std::process::id();
        focus_pid_over(Path::new(&socket), pid, OWN_TRIES, OWN_PAUSE);
    }
}

/// What niri showed before a game was launched, to tell when its first
/// window opens.
#[derive(Debug)]
pub struct FirstWindow {
    /// `None` without niri: no window can be seen, so none is waited for.
    seen: Option<(PathBuf, Vec<u64>)>,
    /// The app ids X11's windows had then, lowercased: other programs'.
    others: Vec<String>,
    /// The process table that names X11's bridge.
    proc_root: PathBuf,
    /// The game is a Linux one: any app id of X11's bridge may be its.
    native: bool,
    /// The connector the game's windows go to, when one was chosen.
    send_to: Option<String>,
}

/// The process X11 windows belong to for niri, whatever game drew them.
const X11_BRIDGE: &str = "xwayland-satell";

impl FirstWindow {
    /// The windows already open. Blocks up to half a second.
    pub fn before() -> FirstWindow {
        let socket = std::env::var_os("NIRI_SOCKET").map(PathBuf::from);
        FirstWindow::over(socket.as_deref(), Path::new("/proc"))
    }

    /// [`before`](FirstWindow::before) with niri at `socket` and the process
    /// table at `proc_root`.
    pub fn over(socket: Option<&Path>, proc_root: &Path) -> FirstWindow {
        let mut others = Vec::new();
        let seen = socket.and_then(|socket| {
            let windows = ask(socket, "Windows", Instant::now() + DEADLINE)?;
            for window in windows.as_array()? {
                let pid = window.get("pid").and_then(Value::as_u64);
                let bridged = pid
                    .and_then(|pid| u32::try_from(pid).ok())
                    .is_some_and(|pid| is_bridge(proc_root, pid));
                if let Some(app) = window.get("app_id").and_then(Value::as_str) {
                    if bridged {
                        others.push(app.to_ascii_lowercase());
                    }
                }
            }
            let ids = windows
                .as_array()?
                .iter()
                .filter_map(|window| window.get("id")?.as_u64())
                .collect();
            Some((socket.to_owned(), ids))
        });
        FirstWindow {
            seen,
            others,
            proc_root: proc_root.to_owned(),
            native: false,
            send_to: None,
        }
    }

    /// Asks for the game's windows on the output `name`.
    #[must_use]
    pub fn send_to(mut self, name: Option<String>) -> FirstWindow {
        self.send_to = name;
        self
    }

    /// What moves this launch's windows to the chosen output; `None` with no
    /// output chosen or without niri.
    pub fn placement(&self, now: Instant) -> Option<Placement> {
        let (socket, before) = self.seen.as_ref()?;
        Some(Placement::new(
            socket.clone(),
            before,
            &self.others,
            self.proc_root.clone(),
            self.native,
            self.send_to.clone()?,
            now,
        ))
    }

    /// The wait for a native program, whose X11 windows carry no Wine app id.
    #[must_use]
    pub fn native(mut self) -> FirstWindow {
        self.native = true;
        self
    }

    /// The first window of the game of the processes `pids`: a new one that
    /// is theirs, or a new X11 one of a Wine or native program (niri gives
    /// the X11 bridge's pid for those, not the game's). `None` while there is none;
    /// `Some(None)` when niri was not there to be asked before the launch, so
    /// no window is waited for.
    pub fn first(&self, pids: &[u32]) -> Option<Option<u64>> {
        let Some((socket, before)) = &self.seen else {
            return Some(None);
        };
        let windows = ask(socket, "Windows", Instant::now() + DEADLINE)?;
        windows.as_array()?.iter().find_map(|window| {
            let id = window.get("id")?.as_u64()?;
            let pid = u32::try_from(window.get("pid")?.as_u64()?).ok()?;
            let own = pids.contains(&pid)
                || ((self.native || wine_app_id(window)) && self.is_bridge(pid));
            (!before.contains(&id) && own).then_some(Some(id))
        })
    }

    fn is_bridge(&self, pid: u32) -> bool {
        is_bridge(&self.proc_root, pid)
    }
}

/// Whether `pid` is X11's bridge.
pub(super) fn is_bridge(proc_root: &Path, pid: u32) -> bool {
    std::fs::read_to_string(proc_root.join(pid.to_string()).join("comm"))
        .is_ok_and(|comm| comm.trim_end().starts_with(X11_BRIDGE))
}

/// Whether the window's app id is one Wine or Proton gives.
pub(super) fn wine_app_id(window: &Value) -> bool {
    window
        .get("app_id")
        .and_then(Value::as_str)
        .map(str::to_ascii_lowercase)
        .is_some_and(|id| id.ends_with(".exe") || id.starts_with("steam_") || id == "wine")
}

/// Makes the output `name` the focused one. niri gives an exclusive layer
/// the keyboard only on that output, and takes the pointer there with it, so
/// a layer drawn on another monitor asks for this first. Best effort, as
/// [`output_of`] blocks.
pub fn focus_output(name: &str) {
    if let Some(socket) = std::env::var_os("NIRI_SOCKET") {
        focus_output_over(Path::new(&socket), name);
    }
}

fn focus_output_over(socket: &Path, name: &str) {
    let action = serde_json::json!({"Action": {"FocusMonitor": {"output": name}}});
    let _ = reply(socket, &action.to_string(), Instant::now() + DEADLINE);
}

fn focus_pid_over(socket: &Path, pid: u32, tries: u32, pause: Duration) {
    for attempt in 0..tries {
        if attempt > 0 {
            std::thread::sleep(pause);
        }
        let window = ask(socket, "Windows", Instant::now() + DEADLINE).and_then(|windows| {
            windows
                .as_array()?
                .iter()
                .find(|window| window.get("pid").and_then(Value::as_u64) == Some(pid.into()))?
                .get("id")?
                .as_u64()
        });
        if let Some(id) = window {
            focus_over(socket, id);
            return;
        }
    }
}

fn focus_over(socket: &Path, window_id: u64) {
    let action = format!(r#"{{"Action":{{"FocusWindow":{{"id":{window_id}}}}}}}"#);
    let _ = reply(socket, &action, Instant::now() + DEADLINE);
}

fn output_over(socket: &Path, window_id: u64) -> Option<String> {
    let until = Instant::now() + DEADLINE;
    let windows = ask(socket, "Windows", until)?;
    let workspace = entry(&windows, window_id)?.get("workspace_id")?.as_u64()?;
    let workspaces = ask(socket, "Workspaces", until)?;
    let output = entry(&workspaces, workspace)?.get("output")?.as_str()?;
    Some(output.to_owned())
}

/// Whether the niri window `window_id` is what its output shows: its
/// workspace is the active one and no other window is on top of it there. A
/// layer surface belongs to an output, not to a window, so one drawn over a
/// game hides itself while this is false. `None` without niri or for an
/// unknown window; blocks as [`output_of`].
pub fn window_in_front(window_id: u64) -> Option<bool> {
    let socket = std::env::var_os("NIRI_SOCKET")?;
    in_front_over(Path::new(&socket), window_id)
}

fn in_front_over(socket: &Path, window_id: u64) -> Option<bool> {
    let until = Instant::now() + DEADLINE;
    let windows = ask(socket, "Windows", until)?;
    let workspace = entry(&windows, window_id)?.get("workspace_id")?.as_u64()?;
    let workspaces = ask(socket, "Workspaces", until)?;
    let workspace = entry(&workspaces, workspace)?;
    let active = workspace.get("is_active")?.as_bool()?;
    // Null while niri knows of no window there; the game's is one.
    let on_top = workspace.get("active_window_id")?.as_u64() == Some(window_id);
    Some(active && on_top)
}

fn entry(list: &Value, id: u64) -> Option<&Value> {
    list.as_array()?
        .iter()
        .find(|entry| entry.get("id").and_then(Value::as_u64) == Some(id))
}

/// What niri answers `request` with: the value under `Ok.<request>`.
pub(super) fn ask(socket: &Path, request: &str, until: Instant) -> Option<Value> {
    let mut answer = reply(socket, &format!("\"{request}\""), until)?;
    answer.get_mut("Ok")?.get_mut(request).map(Value::take)
}

/// niri's answer to the JSON line `request`.
pub(super) fn reply(socket: &Path, request: &str, until: Instant) -> Option<Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_write_timeout(Some(DEADLINE)).ok()?;
    stream.write_all(format!("{request}\n").as_bytes()).ok()?;
    let mut reader = BufReader::new(stream.take(MAX_REPLY));
    let mut reply = Vec::new();
    while !reply.ends_with(b"\n") {
        let left = until.checked_duration_since(Instant::now())?;
        // A zero timeout is an error, so a spent deadline ends here too.
        reader
            .get_ref()
            .get_ref()
            .set_read_timeout(Some(left))
            .ok()?;
        let chunk = reader.fill_buf().ok()?;
        if chunk.is_empty() {
            return None;
        }
        let read = chunk.len();
        reply.extend_from_slice(chunk);
        reader.consume(read);
    }
    serde_json::from_slice(&reply).ok()
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::thread;

    use super::*;

    const WINDOWS: &str = r#"{"Ok":{"Windows":[{"id":4,"workspace_id":2},{"id":6,"workspace_id":2},{"id":7,"workspace_id":5},{"id":8,"workspace_id":null}]}}"#;
    const WORKSPACES: &str = r#"{"Ok":{"Workspaces":[{"id":2,"output":"DP-1","is_active":true,"active_window_id":4},{"id":5,"output":"HDMI-A-1","is_active":false,"active_window_id":7}]}}"#;

    /// A niri that answers `connections` requests, one a connection.
    fn niri(name: &str, connections: usize) -> std::io::Result<PathBuf> {
        let path = std::env::temp_dir().join(format!("pirita-niri-{name}-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        thread::spawn(move || {
            for stream in listener.incoming().take(connections).flatten() {
                let mut request = String::new();
                if BufReader::new(&stream).read_line(&mut request).is_err() {
                    continue;
                }
                let reply = match request.trim_end() {
                    r#""Windows""# => WINDOWS,
                    r#""Workspaces""# => WORKSPACES,
                    _ => r#"{"Err":"unknown"}"#,
                };
                let _ = writeln!(&stream, "{reply}");
            }
        });
        Ok(path)
    }

    #[test]
    fn a_window_is_in_front_while_its_workspace_is_shown_with_it_on_top() -> std::io::Result<()> {
        let path = niri("front", 8)?;
        assert_eq!(in_front_over(&path, 4), Some(true));
        assert_eq!(
            in_front_over(&path, 6),
            Some(false),
            "another window of the workspace is in front of it"
        );
        assert_eq!(in_front_over(&path, 7), Some(false), "workspace not shown");
        assert_eq!(in_front_over(&path, 8), None, "no workspace");
        assert_eq!(in_front_over(&path, 99), None, "no window");
        Ok(())
    }

    #[test]
    fn the_output_of_a_window_is_its_workspaces() -> std::io::Result<()> {
        let socket = niri("known", 4)?;
        assert_eq!(output_over(&socket, 7).as_deref(), Some("HDMI-A-1"));
        assert_eq!(output_over(&socket, 4).as_deref(), Some("DP-1"));
        std::fs::remove_file(socket)
    }

    #[test]
    fn focusing_a_window_asks_niri_for_it() -> std::io::Result<()> {
        let path = std::env::temp_dir().join(format!("pirita-niri-focus-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        let server = thread::spawn(move || {
            let mut request = String::new();
            let (stream, _) = listener.accept()?;
            BufReader::new(&stream).read_line(&mut request)?;
            writeln!(&stream, r#"{{"Ok":"Handled"}}"#)?;
            std::io::Result::Ok(request)
        });
        focus_over(&path, 7);
        let request = server.join().unwrap_or_else(|_| Ok(String::new()))?;
        assert_eq!(request.trim_end(), r#"{"Action":{"FocusWindow":{"id":7}}}"#);
        std::fs::remove_file(path)
    }

    #[test]
    fn an_unknown_window_leaves_the_choice_to_niri() -> std::io::Result<()> {
        let socket = niri("unknown", 2)?;
        assert_eq!(output_over(&socket, 99), None);
        assert_eq!(output_over(&socket, 8), None);
        std::fs::remove_file(&socket)?;
        assert_eq!(output_over(&socket, 7), None);
        Ok(())
    }

    #[test]
    fn focusing_an_output_asks_niri_for_it() -> std::io::Result<()> {
        let path = std::env::temp_dir().join(format!("pirita-niri-monitor-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        let server = thread::spawn(move || {
            let mut request = String::new();
            let (stream, _) = listener.accept()?;
            BufReader::new(&stream).read_line(&mut request)?;
            writeln!(&stream, r#"{{"Ok":"Handled"}}"#)?;
            std::io::Result::Ok(request)
        });
        focus_output_over(&path, "DP-1");
        let request = server.join().unwrap_or_else(|_| Ok(String::new()))?;
        assert_eq!(
            request.trim_end(),
            r#"{"Action":{"FocusMonitor":{"output":"DP-1"}}}"#
        );
        std::fs::remove_file(path)
    }

    #[test]
    fn a_game_has_a_window_once_a_new_one_is_its_own() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("pirita-bridge-{}", std::process::id()));
        std::fs::create_dir_all(root.join("90"))?;
        std::fs::write(root.join("90/comm"), "xwayland-satell\n")?;
        let path = root.join("niri");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        let server = thread::spawn(move || {
            // Before; a stranger's; the game's own; an X11 Wine window.
            let replies = [
                r#"{"Ok":{"Windows":[{"id":1,"pid":90,"app_id":"steam_proton"}]}}"#,
                r#"{"Ok":{"Windows":[{"id":1,"pid":90,"app_id":"steam_proton"},{"id":2,"pid":7,"app_id":"kitty"},{"id":3,"pid":90,"app_id":"gimp"}]}}"#,
                r#"{"Ok":{"Windows":[{"id":4,"pid":42,"app_id":"game"}]}}"#,
                r#"{"Ok":{"Windows":[{"id":5,"pid":90,"app_id":"Game.exe"}]}}"#,
            ];
            for reply in replies {
                let (stream, _) = listener.accept()?;
                let mut request = String::new();
                BufReader::new(&stream).read_line(&mut request)?;
                writeln!(&stream, "{reply}")?;
            }
            std::io::Result::Ok(())
        });
        let window = FirstWindow::over(Some(&path), &root);
        assert_eq!(window.first(&[42]), None);
        assert_eq!(window.first(&[42]), Some(Some(4)));
        assert_eq!(window.first(&[42]), Some(Some(5)));
        server.join().unwrap_or(Ok(()))?;
        assert_eq!(FirstWindow::over(None, &root).first(&[]), Some(None));
        std::fs::remove_dir_all(root)
    }

    #[test]
    fn a_native_game_takes_any_new_window_of_the_x11_bridge() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("pirita-native-{}", std::process::id()));
        std::fs::create_dir_all(root.join("90"))?;
        std::fs::write(root.join("90/comm"), "xwayland-satell\n")?;
        let path = root.join("niri");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        let server = thread::spawn(move || {
            let replies = [
                r#"{"Ok":{"Windows":[]}}"#,
                r#"{"Ok":{"Windows":[{"id":3,"pid":90,"app_id":"gimp"}]}}"#,
            ];
            for reply in replies {
                let (stream, _) = listener.accept()?;
                let mut request = String::new();
                BufReader::new(&stream).read_line(&mut request)?;
                writeln!(&stream, "{reply}")?;
            }
            std::io::Result::Ok(())
        });
        let window = FirstWindow::over(Some(&path), &root).native();
        assert_eq!(window.first(&[42]), Some(Some(3)));
        server.join().unwrap_or(Ok(()))?;
        std::fs::remove_dir_all(root)
    }

    #[test]
    fn our_own_window_is_focused_once_niri_lists_it() -> std::io::Result<()> {
        let path = std::env::temp_dir().join(format!("pirita-niri-own-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        let server = thread::spawn(move || {
            let mut asked = Vec::new();
            let replies = [
                r#"{"Ok":{"Windows":[{"id":4,"pid":11}]}}"#,
                r#"{"Ok":{"Windows":[{"id":4,"pid":11},{"id":9,"pid":42}]}}"#,
                r#"{"Ok":"Handled"}"#,
            ];
            for reply in replies {
                let (stream, _) = listener.accept()?;
                let mut request = String::new();
                BufReader::new(&stream).read_line(&mut request)?;
                writeln!(&stream, "{reply}")?;
                asked.push(request.trim_end().to_owned());
            }
            std::io::Result::Ok(asked)
        });
        focus_pid_over(&path, 42, 3, Duration::from_millis(1));
        let asked = server.join().unwrap_or_else(|_| Ok(Vec::new()))?;
        assert_eq!(
            asked,
            [
                r#""Windows""#,
                r#""Windows""#,
                r#"{"Action":{"FocusWindow":{"id":9}}}"#
            ]
        );
        std::fs::remove_file(path)
    }
}
