//! The loop's exit signals (SIGINT and SIGTERM), without a blocked signal
//! mask: the process stops cleanly on either, and no thread or child process
//! it starts inherits a mask that hides them.
//!
//! calloop's `Signals` source reads a signalfd, which needs the signals
//! blocked in the creating thread, so every thread spawned later and every
//! `std::process::Command` child inherits SIGINT and SIGTERM as blocked: a
//! `gst-launch-1.0 -e` never saw the SIGINT that ends its file (SEL-RUST-4),
//! and any child that relies on one from outside would ignore it. A handler
//! has no such cost: `exec` resets a handled signal to its default and the
//! mask is untouched.

use std::{
    cell::RefCell,
    io::{ErrorKind, Read},
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixStream,
    },
    rc::Rc,
};

use calloop::{generic::Generic, Interest, LoopHandle, Mode, PostAction};
use signal_hook::{
    consts::{SIGINT, SIGTERM},
    low_level::{pipe, unregister},
    SigId,
};

use crate::runtime::RuntimeError;

/// The signals that stop the loop, with the name the log gives them.
const EXIT: [(i32, &str); 2] = [(SIGINT, "SIGINT"), (SIGTERM, "SIGTERM")];

/// The read end of a signal's self-pipe, with its handler: dropping it
/// restores the signal's default action.
struct Wake {
    read: UnixStream,
    handler: Option<SigId>,
}

impl AsFd for Wake {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.read.as_fd()
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        if let Some(handler) = self.handler.take() {
            unregister(handler);
        }
    }
}

fn loop_error(what: &'static str) -> impl FnOnce(std::io::Error) -> RuntimeError {
    move |source| RuntimeError::Loop {
        what,
        source: source.into(),
    }
}

/// Calls `on_exit` with the signal's name each time the process gets SIGINT
/// or SIGTERM, from the loop. The handlers leave when the loop drops the
/// sources.
pub(crate) fn insert<D: 'static>(
    handle: &LoopHandle<'static, D>,
    on_exit: impl FnMut(&mut D, &'static str) + 'static,
) -> Result<(), RuntimeError> {
    let on_exit = Rc::new(RefCell::new(on_exit));
    for (signal, name) in EXIT {
        let (read, write) = UnixStream::pair().map_err(loop_error("create the signal pipe"))?;
        read.set_nonblocking(true)
            .map_err(loop_error("create the signal pipe"))?;
        let handler =
            pipe::register(signal, write).map_err(loop_error("register the signal handler"))?;
        let on_exit = Rc::clone(&on_exit);
        handle
            .insert_source(
                Generic::new(
                    Wake {
                        read,
                        handler: Some(handler),
                    },
                    Interest::READ,
                    Mode::Level,
                ),
                move |_, wake, data| {
                    // The handler wrote a byte per signal; the bytes carry
                    // nothing.
                    let mut bytes = [0_u8; 16];
                    loop {
                        match (&wake.read).read(&mut bytes) {
                            Ok(0) => break,
                            Ok(_) => {}
                            Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                            Err(error) if error.kind() == ErrorKind::Interrupted => {}
                            Err(error) => return Err(error),
                        }
                    }
                    (on_exit.borrow_mut())(data, name);
                    Ok(PostAction::Continue)
                },
            )
            .map_err(|err| RuntimeError::Loop {
                what: "insert the signal source",
                source: err.error,
            })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{process::Command, time::Duration};

    use calloop::EventLoop;

    use super::*;

    /// The `SigBlk` mask of a child that reads its own status.
    fn child_mask() -> u64 {
        let out = Command::new("sh")
            .args(["-c", "grep SigBlk /proc/self/status"])
            .output()
            .expect("sh runs");
        let text = String::from_utf8(out.stdout).expect("text");
        let hex = text.trim().trim_start_matches("SigBlk:").trim();
        u64::from_str_radix(hex, 16).expect("a hexadecimal mask")
    }

    #[test]
    fn exit_signals_stop_the_loop_and_leave_no_mask_to_a_child() {
        let mut event_loop: EventLoop<'static, Vec<&'static str>> =
            EventLoop::try_new().expect("a loop");
        let handle = event_loop.handle();
        insert(&handle, |seen, name| seen.push(name)).expect("the source");

        // A child started on this thread inherits no blocked signal.
        assert_eq!(child_mask(), 0, "the child inherits the loop's mask");

        // Each signal reaches the loop, from any thread of the process.
        let mut seen = Vec::new();
        for (raised, signal) in [
            (rustix::process::Signal::TERM, "SIGTERM"),
            (rustix::process::Signal::INT, "SIGINT"),
        ] {
            rustix::process::kill_process(rustix::process::getpid(), raised).expect("kill");
            event_loop
                .dispatch(Some(Duration::from_secs(2)), &mut seen)
                .expect("dispatch");
            assert_eq!(seen.last(), Some(&signal));
        }
        assert_eq!(seen.len(), 2);
    }
}
