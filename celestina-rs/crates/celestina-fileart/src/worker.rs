//! PDF and SVG are drawn in a child of this same binary, under resource limits
//! and a deadline: a file that loops, recurses or balloons takes the child, not
//! the application.

use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{getrlimit, setrlimit, Resource, Rlimit};

use crate::{pdf, picture, Art, MAX_SIDE};

const FLAG: &str = "--celestina-fileart-draw";
/// Opens the child's answer, ahead of the pixels.
const MAGIC: &[u8] = b"FART";
/// Wall clock a child gets before it is killed.
const DEADLINE: Duration = Duration::from_secs(4);
const CPU_SECONDS: u64 = 4;
/// Address space a child may add to what the binary and its libraries map.
const HEADROOM: u64 = 1024 * 1024 * 1024;

static HOOKED: AtomicBool = AtomicBool::new(false);

pub(crate) enum Job<'a> {
    Pdf(&'a Path),
    Svg(&'a [u8]),
}

/// Call first in `main`, before any thread or window: a process started to
/// draw does that and exits here. Without this call [`crate::art`] gives no
/// picture for PDF and SVG, which are never drawn in the caller's process.
pub fn run_if_asked() {
    HOOKED.store(true, Ordering::Relaxed);
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().as_deref() != Some(OsStr::new(FLAG)) {
        return;
    }
    let drawn = child(arguments).is_some();
    std::process::exit(i32::from(!drawn));
}

fn limit(resource: Resource, value: u64) -> Option<()> {
    let value = getrlimit(resource)
        .maximum
        .map_or(value, |hard| hard.min(value));
    let limit = Rlimit {
        current: Some(value),
        maximum: Some(value),
    };
    setrlimit(resource, limit).ok()
}

/// Bytes of address space this process holds now.
fn mapped() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmSize:"))?;
    let kilobytes: u64 = line.split_whitespace().next()?.parse().ok()?;
    Some(kilobytes * 1024)
}

fn child(mut arguments: impl Iterator<Item = OsString>) -> Option<()> {
    limit(Resource::Core, 0)?;
    limit(Resource::Cpu, CPU_SECONDS)?;
    limit(Resource::As, mapped()?.saturating_add(HEADROOM))?;
    let kind = arguments.next()?;
    let side: u32 = arguments.next()?.to_str()?.parse().ok()?;
    if side == 0 || side > MAX_SIDE {
        return None;
    }
    let art = match kind.to_str()? {
        "pdf" => pdf::draw(Path::new(&arguments.next()?), side)?,
        "svg" => {
            let mut bytes = Vec::new();
            io::stdin()
                .lock()
                .take(picture::MAX_SVG_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            picture::rasterize(&bytes, side)?
        }
        _ => return None,
    };
    let mut answer = io::stdout().lock();
    answer.write_all(MAGIC).ok()?;
    answer.write_all(&art.rgba).ok()?;
    answer.flush().ok()
}

/// The job drawn by a child; `None` on any failure.
pub(crate) fn draw(job: Job<'_>, side: u32) -> Option<Art> {
    if !HOOKED.load(Ordering::Relaxed) {
        return None;
    }
    // Still this binary after it has been redeployed.
    let mut command = Command::new("/proc/self/exe");
    command.arg(FLAG);
    let input = match job {
        Job::Pdf(path) => {
            command.arg("pdf").arg(side.to_string()).arg(path);
            command.stdin(Stdio::null());
            None
        }
        Job::Svg(bytes) => {
            command.arg("svg").arg(side.to_string());
            command.stdin(Stdio::piped());
            Some(bytes)
        }
    };
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let pipe = child.stdin.take();
    let output = child.stdout.take();
    let length = u64::from(side) * u64::from(side) * 4;
    let cap = MAGIC.len() as u64 + length;
    let (status, answer) = thread::scope(|scope| {
        if let (Some(mut pipe), Some(bytes)) = (pipe, input) {
            // A child that stops reading closes the pipe.
            scope.spawn(move || pipe.write_all(bytes));
        }
        let reader = scope.spawn(move || {
            let mut answer = Vec::new();
            output?.take(cap + 1).read_to_end(&mut answer).ok()?;
            Some(answer)
        });
        (wait(&mut child), reader.join().ok().flatten())
    });
    let answer = answer?;
    if !status?.success() || answer.len() as u64 != cap || !answer.starts_with(MAGIC) {
        return None;
    }
    let rgba = answer[MAGIC.len()..].to_vec();
    picture::visible(Art { rgba, side })
}

/// The child's end, killed at the deadline. Always reaped.
fn wait(child: &mut Child) -> Option<ExitStatus> {
    let until = Instant::now() + DEADLINE;
    let mut pause = Duration::from_millis(1);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < until => {
                thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(20));
            }
            _ => {
                // Either may fail only for a child already gone.
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}
