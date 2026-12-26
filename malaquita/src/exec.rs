//! Bounded child runs for the page reads: exit code and output within a deadline.

use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// What a finished child said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Capture {
    /// `None` when a signal or the deadline ended it.
    pub exit: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// The first `name` found on the search path.
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn read_capped(mut source: impl Read, cap: u64) -> String {
    let mut buffer = Vec::new();
    let _ = (&mut source).take(cap).read_to_end(&mut buffer);
    // The rest is drained so the child never blocks on a full pipe.
    let _ = io::copy(&mut source, &mut io::sink());
    String::from_utf8_lossy(&buffer).into_owned()
}

/// The last `max` bytes of a text file, starting at a whole line.
///
/// # Errors
/// The file could not be read.
pub fn read_tail(path: &Path, max: u64) -> io::Result<String> {
    use std::io::{Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let start = len.saturating_sub(max);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if start == 0 {
        return Ok(text);
    }
    Ok(text
        .split_once('\n')
        .map(|(_, rest)| rest.to_owned())
        .unwrap_or_default())
}

/// Runs `program args` with `LC_ALL=C`, keeping at most `cap` bytes of each stream and
/// killing it when `timeout` passes.
///
/// # Errors
/// The program could not be started.
pub fn capture(program: &Path, args: &[&str], timeout: Duration, cap: u64) -> io::Result<Capture> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let out = child
        .stdout
        .take()
        .map(|s| thread::spawn(move || read_capped(s, cap)));
    let err = child
        .stderr
        .take()
        .map(|s| thread::spawn(move || read_capped(s, cap)));
    let deadline = Instant::now() + timeout;
    let exit = loop {
        match child.try_wait()? {
            Some(status) => break status.code(),
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => thread::sleep(Duration::from_millis(20)),
        }
    };
    let join = |handle: Option<thread::JoinHandle<String>>| {
        handle.and_then(|h| h.join().ok()).unwrap_or_default()
    };
    Ok(Capture {
        exit,
        stdout: join(out),
        stderr: join(err),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_and_streams_come_back() {
        let sh = which("sh").expect("sh");
        let got = capture(
            &sh,
            &["-c", "echo out; echo err >&2; exit 3"],
            Duration::from_secs(5),
            1024,
        )
        .expect("run");
        assert_eq!(got.exit, Some(3));
        assert_eq!(got.stdout.trim(), "out");
        assert_eq!(got.stderr.trim(), "err");
    }

    #[test]
    fn a_stalled_child_is_killed() {
        let sh = which("sh").expect("sh");
        let got = capture(&sh, &["-c", "sleep 30"], Duration::from_millis(100), 1024).expect("run");
        assert_eq!(got.exit, None);
    }
}
