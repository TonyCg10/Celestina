//! "Cerrar el juego": resume the frozen game, ask its processes to end, kill
//! what is left after a grace period, then stop the prefix's wineserver when
//! no other program shares it.

use std::time::{Duration, Instant};

/// The wait between `SIGTERM` and `SIGKILL`.
pub const GRACE: Duration = Duration::from_secs(10);

/// What closing needs from the host; tests record the calls.
pub trait Host {
    /// Asks Melibea to resume the window (or the focused one on `None`).
    fn resume(&mut self, window_id: Option<u64>);
    /// The launch's processes still alive.
    fn alive(&mut self) -> Vec<u32>;
    fn terminate(&mut self, pid: u32);
    fn kill(&mut self, pid: u32);
    /// `wineserver -k` with the prefix's `WINEPREFIX`.
    fn kill_wineserver(&mut self);
    fn sleep(&mut self, duration: Duration);
}

pub fn close(
    host: &mut impl Host,
    state: super::pause::PauseState,
    others_using_prefix: bool,
    grace: Duration,
) {
    // A frozen process does not run its signal handlers: thaw it first. A
    // running game is left alone: a resume without a window id would reach
    // the focused window.
    if let super::pause::PauseState::Paused { window_id } = state {
        host.resume(window_id);
    }
    for pid in host.alive() {
        host.terminate(pid);
    }
    let start = Instant::now();
    let step = Duration::from_millis(200).min(grace);
    while !host.alive().is_empty() && start.elapsed() < grace {
        host.sleep(step);
    }
    for pid in host.alive() {
        host.kill(pid);
    }
    if !others_using_prefix {
        host.kill_wineserver();
    }
}

/// The real host: Melibea for the resume, `/proc` for the processes,
/// signals by pid, the runner's `wineserver`.
pub struct SystemHost<'a> {
    pub client: Option<&'a super::melibea::Client>,
    pub token: &'a str,
    /// `None` for a native program: there is no prefix to stop.
    pub wineserver: Option<&'a std::path::Path>,
    /// The prefix's environment (`prefix_env`), for `wineserver -k`.
    pub env: &'a [(String, String)],
    /// `wineserver -k` runs in a sandbox with the game's binds, so it
    /// reaches the server through the same shared folder.
    pub sandbox: &'a crate::sandbox::Sandbox,
}

impl SystemHost<'_> {
    fn signal(pid: u32, signal: rustix::process::Signal) {
        let Some(pid) = i32::try_from(pid)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
        else {
            return;
        };
        // The process may have ended since the scan.
        let _ = rustix::process::kill_process(pid, signal);
    }
}

impl Host for SystemHost<'_> {
    fn resume(&mut self, window_id: Option<u64>) {
        let Some(client) = self.client else {
            return;
        };
        // Resume, never a toggle: it leaves a window that is not suspended as
        // it is.
        let request = melibea_client::Request::Resume { window_id };
        if let Err(error) = client.send(request) {
            eprintln!("pirita: resume before closing: {error}");
        }
    }

    fn alive(&mut self) -> Vec<u32> {
        super::liveness::scan(
            std::path::Path::new(super::PROC),
            std::path::Path::new(super::CGROUP),
            self.token,
        )
        .alive
    }

    fn terminate(&mut self, pid: u32) {
        Self::signal(pid, rustix::process::Signal::TERM);
    }

    fn kill(&mut self, pid: u32) {
        Self::signal(pid, rustix::process::Signal::KILL);
    }

    fn kill_wineserver(&mut self) {
        let Some(wineserver) = self.wineserver else {
            return;
        };
        let inner = [wineserver.as_os_str().to_owned(), "-k".into()];
        let command = match self
            .sandbox
            .command(&[], &inner, self.env, std::path::Path::new("/"))
        {
            Ok(command) => command,
            Err(error) => {
                eprintln!("pirita: wineserver -k: {error}");
                return;
            }
        };
        let limits = crate::child::Limits {
            timeout: Duration::from_secs(10),
            max_output: 4096,
        };
        if let Err(error) = crate::child::run(command, limits, None, &mut || true) {
            eprintln!("pirita: wineserver -k: {error}");
        }
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}
