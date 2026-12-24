//! How the daemon ends: on `SIGTERM` (every `systemctl stop`) or `SIGINT`,
//! `main` returns instead of being killed, so device threads restore what
//! they diverted and the virtual input device is released.

use std::io;

use async_signal::{Signal, Signals};
use futures_lite::{future, StreamExt};

/// The handlers, installed; a signal that arrives from here on is waited for
/// rather than killing the process.
pub(crate) struct Termination {
    signals: Signals,
}

impl Termination {
    pub(crate) fn install() -> io::Result<Self> {
        Ok(Self {
            signals: Signals::new([Signal::Term, Signal::Int])?,
        })
    }

    /// Blocks until one of the signals arrives, and names it.
    pub(crate) fn wait(mut self) -> &'static str {
        future::block_on(async {
            match self.signals.next().await {
                Some(Ok(Signal::Int)) => "SIGINT",
                Some(Ok(_)) => "SIGTERM",
                Some(Err(_)) | None => "signal stream closed",
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sigterm_ends_the_wait_instead_of_the_process() -> io::Result<()> {
        let termination = Termination::install()?;
        rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::TERM)?;
        assert_eq!(termination.wait(), "SIGTERM");
        Ok(())
    }
}
