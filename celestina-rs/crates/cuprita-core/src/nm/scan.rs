//! The Wi-Fi scan's pure parts: how long a requested scan reads as running,
//! and which refusals of `RequestScan` are not errors.

use std::time::{Duration, Instant};

use crate::error::NetworkError;

/// How long a scan whose request was accepted counts as running when the
/// radio does not report an earlier end.
const SCAN_WINDOW: Duration = Duration::from_secs(10);

/// A scan whose request NetworkManager accepted. The clock and the radio's
/// `LastScan` (the time of its last finished scan, `-1` before the first)
/// are passed in, so nothing here sleeps or reads the bus.
#[derive(Debug, Clone, Copy)]
pub(super) struct ScanWindow {
    until: Instant,
    /// `LastScan` when the request was made; `None` when it could not be read.
    baseline: Option<i64>,
}

impl ScanWindow {
    pub(super) fn start(now: Instant, baseline: Option<i64>) -> Self {
        Self {
            until: now.checked_add(SCAN_WINDOW).unwrap_or(now),
            baseline,
        }
    }

    /// Running for ten seconds after the request, or until `LastScan` moves
    /// past what it was at the request (the radio finished a scan). When
    /// either reading is missing only the clock decides.
    pub(super) fn is_running(&self, now: Instant, last_scan: Option<i64>) -> bool {
        if now >= self.until {
            return false;
        }
        match (self.baseline, last_scan) {
            (Some(before), Some(last)) => last <= before,
            _ => true,
        }
    }
}

/// Whether a D-Bus error name is NetworkManager refusing a scan for coming
/// too soon after the last one (or while the radio is busy or unmanaged):
/// `Device.NotAllowed`. That is not a failure of the call.
pub(super) fn is_scan_refusal(name: &str) -> bool {
    name.rsplit('.').next() == Some("NotAllowed")
}

/// What one radio did with a scan request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ScanAttempt {
    Accepted,
    /// Refused for coming too soon (see `is_scan_refusal`): not an error.
    Refused,
    Failed(NetworkError),
}

/// The result of asking every radio: `Ok(true)` when at least one accepted
/// (whatever the others did), `Ok(false)` when none accepted and none really
/// failed, and the first real failure otherwise.
pub(super) fn aggregate_scans(attempts: Vec<ScanAttempt>) -> Result<bool, NetworkError> {
    let mut accepted = false;
    let mut failure = None;
    for attempt in attempts {
        match attempt {
            ScanAttempt::Accepted => accepted = true,
            ScanAttempt::Refused => {}
            ScanAttempt::Failed(error) => {
                failure.get_or_insert(error);
            }
        }
    }
    match (accepted, failure) {
        (true, _) => Ok(true),
        (false, Some(error)) => Err(error),
        (false, None) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scan_reads_as_running_for_ten_seconds() {
        let start = Instant::now();
        let window = ScanWindow::start(start, Some(500));
        assert!(window.is_running(start, Some(500)));
        assert!(window.is_running(start + Duration::from_millis(9_999), Some(500)));
        assert!(!window.is_running(start + Duration::from_secs(10), Some(500)));
        assert!(!window.is_running(start + Duration::from_secs(60), Some(500)));
    }

    #[test]
    fn a_finished_scan_ends_the_window_early() {
        let start = Instant::now();
        let window = ScanWindow::start(start, Some(500));
        let soon = start + Duration::from_secs(2);
        // `LastScan` moved on: the radio finished a scan after the request.
        assert!(!window.is_running(soon, Some(501)));
        assert!(window.is_running(soon, Some(499)));
    }

    #[test]
    fn without_a_reading_only_the_clock_decides() {
        let start = Instant::now();
        let soon = start + Duration::from_secs(2);
        assert!(ScanWindow::start(start, None).is_running(soon, Some(900)));
        assert!(ScanWindow::start(start, Some(500)).is_running(soon, None));
    }

    #[test]
    fn scanning_too_often_is_not_an_error() {
        assert!(is_scan_refusal(
            "org.freedesktop.NetworkManager.Device.NotAllowed"
        ));
        assert!(is_scan_refusal("NotAllowed"));
        assert!(!is_scan_refusal(
            "org.freedesktop.NetworkManager.PermissionDenied"
        ));
        assert!(!is_scan_refusal("org.freedesktop.DBus.Error.AccessDenied"));
        assert!(!is_scan_refusal(
            "org.freedesktop.NetworkManager.Device.NotAllowedAtAll"
        ));
        assert!(!is_scan_refusal(""));
    }

    #[test]
    fn one_accepting_radio_makes_the_scan_a_success() {
        use ScanAttempt::{Accepted, Failed, Refused};
        assert_eq!(aggregate_scans(vec![Accepted]), Ok(true));
        assert_eq!(
            aggregate_scans(vec![Failed(NetworkError::Denied), Accepted]),
            Ok(true)
        );
        assert_eq!(
            aggregate_scans(vec![Accepted, Failed(NetworkError::Busy)]),
            Ok(true)
        );
        assert_eq!(aggregate_scans(vec![Refused, Accepted]), Ok(true));
    }

    #[test]
    fn a_scan_fails_only_when_no_radio_accepted_and_one_really_failed() {
        use ScanAttempt::{Failed, Refused};
        assert_eq!(
            aggregate_scans(vec![Refused, Failed(NetworkError::Denied)]),
            Err(NetworkError::Denied)
        );
        assert_eq!(aggregate_scans(vec![Refused, Refused]), Ok(false));
        assert_eq!(aggregate_scans(vec![]), Ok(false));
    }
}
