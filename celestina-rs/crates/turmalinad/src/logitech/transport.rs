//! A `hidraw` node as a HID++ transport: writes go straight to the node, a
//! reader thread polls it and feeds a bounded channel of reports.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use turmalina_hidpp::{HidppError, Transport};

/// Reports waiting for the device thread; past it new ones are dropped.
const QUEUE: usize = 256;
/// A HID++ report is 20 bytes; other reports of the node are cut here.
const REPORT_MAX: usize = 64;
/// How often the reader looks at its stop flag.
const POLL: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 200_000_000,
};

pub(crate) struct Hidraw {
    file: File,
    reports: Receiver<Vec<u8>>,
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}

impl Hidraw {
    pub(crate) fn open(path: &Path) -> std::io::Result<Hidraw> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let mut source = file.try_clone()?;
        let (tx, reports) = mpsc::sync_channel(QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let reader = thread::Builder::new()
            .name("turmalina-hidraw".into())
            .spawn(move || {
                let mut buf = [0u8; REPORT_MAX];
                while !flag.load(Ordering::Relaxed) {
                    let mut fds = [PollFd::new(&source, PollFlags::IN)];
                    match poll(&mut fds, Some(&POLL)) {
                        Ok(0) | Err(rustix::io::Errno::INTR) => continue,
                        Ok(_) => {}
                        Err(_) => return,
                    }
                    if fds[0]
                        .revents()
                        .intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL)
                    {
                        return;
                    }
                    match source.read(&mut buf) {
                        Err(e)
                            if matches!(
                                e.kind(),
                                std::io::ErrorKind::Interrupted | std::io::ErrorKind::WouldBlock
                            ) =>
                        {
                            continue
                        }
                        // A removed node reads as end of file or an error.
                        Ok(0) | Err(_) => return,
                        Ok(n) => {
                            let _ = tx.try_send(buf[..n].to_vec());
                        }
                    }
                }
            })?;
        Ok(Hidraw {
            file,
            reports,
            stop,
            reader: Some(reader),
        })
    }

    fn write(&mut self, report: &[u8]) -> Result<(), HidppError> {
        self.file
            .write_all(report)
            .map_err(|e| HidppError::Transport(e.to_string()))
    }
}

impl Transport for Hidraw {
    fn send(&mut self, report: &[u8; 20]) -> Result<(), HidppError> {
        self.write(report)
    }

    fn send_short(&mut self, report: &[u8; 7]) -> Result<(), HidppError> {
        self.write(report)
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, HidppError> {
        match self.reports.recv_timeout(timeout) {
            Ok(report) => Ok(Some(report)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                Err(HidppError::Transport("the node is gone".to_owned()))
            }
        }
    }
}

impl Drop for Hidraw {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}
