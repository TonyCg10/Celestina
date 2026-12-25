//! The cover worker's real host: `curl` downloads and `celestina-app`'s bounded picture decoder.

use std::{
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use celestina_core::CancellationToken;
use pirita_io::{
    covers::{CoverIo, Date},
    steamgriddb::{self, ApiKey, GameHit, Grid, SgdbError},
};

/// The pixels a picture is test-decoded at: the decoder's bounds are the check.
const CHECK_PX: (u32, u32) = (150, 225);

/// The real host: the `curl` the tools check found, and the decoder.
pub struct HostIo {
    curl: PathBuf,
    cancel: CancellationToken,
    start: Instant,
}

impl HostIo {
    pub fn new(curl: PathBuf) -> HostIo {
        HostIo {
            curl,
            cancel: CancellationToken::new(),
            start: Instant::now(),
        }
    }
}

impl CoverIo for HostIo {
    fn search(&self, key: &ApiKey, term: &str) -> Result<Vec<GameHit>, SgdbError> {
        steamgriddb::search(&self.curl, key, term)
    }

    fn grids(&self, key: &ApiKey, game: u64) -> Result<Vec<Grid>, SgdbError> {
        steamgriddb::grids(&self.curl, key, game)
    }

    fn fetch(&self, url: &str, dest: &Path) -> Result<(), SgdbError> {
        steamgriddb::fetch_image(&self.curl, url, dest, &self.cancel).map(|_| ())
    }

    fn accepts(&self, path: &Path) -> bool {
        celestina_app::pictures::decode_file(path, CHECK_PX).is_some()
    }

    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep(&self, time: Duration) {
        thread::sleep(time);
    }

    fn today(&self) -> Date {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Date(seconds / 86_400)
    }
}
