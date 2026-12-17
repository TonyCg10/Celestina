//! The mirror window's Qt-free half: libmpv options for the FIFO stream, the
//! daemon's link state and the watcher that follows it.

use std::time::Duration;

use crate::devices::MirrorBus;
use crate::lifecycle::Guard;

/// How often the daemon's link state is read.
const WATCH_INTERVAL: Duration = Duration::from_millis(400);

/// The daemon's link state, `state|video|width height|reason|input`, taken
/// apart.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Link {
    pub state: String,
    pub video: String,
    pub width: i32,
    pub height: i32,
    /// Why it failed, the daemon's word; empty unless `state` is `failed`.
    pub reason: String,
    /// The phone cannot play touches: its accessibility service is off.
    pub input_off: bool,
}

/// Splits a link line; a missing or malformed part reads as empty or 0.
pub fn parse_link(link: &str) -> Link {
    let mut parts = link.split('|');
    let state = parts.next().unwrap_or("").to_owned();
    let video = parts.next().unwrap_or("").to_owned();
    let picture = parts.next().unwrap_or("");
    let reason = parts.next().unwrap_or("").to_owned();
    let input_off = parts.next() == Some("off");
    let mut dims = picture
        .split_whitespace()
        .filter_map(|n| n.parse::<i32>().ok());
    Link {
        state,
        video,
        width: dims.next().unwrap_or(0),
        height: dims.next().unwrap_or(0),
        reason,
        input_off,
    }
}

/// Blocks reading the daemon's link line while the owner is open and calls
/// `on_change` with each new one; an empty line means no bus or no link. One
/// connection serves every round, so a daemon that restarts is found again;
/// only a connection that never opened is retried.
pub fn watch_link(guard: &Guard, mut on_change: impl FnMut(String)) {
    let mut last = String::new();
    let mut bus: Option<MirrorBus> = None;
    while guard.open() {
        if bus.is_none() {
            bus = MirrorBus::open().ok();
        }
        let now = match bus.as_ref().map(MirrorBus::link) {
            Some(Ok(now)) => now,
            // The connection stays: a daemon that is down or restarting is
            // asked again over it.
            Some(Err(_)) | None => String::new(),
        };
        if now != last {
            last = now.clone();
            on_change(now);
        }
        std::thread::sleep(WATCH_INTERVAL);
    }
}

/// libmpv the way the mirror wants it: the raw stream from the FIFO, the
/// least delay the demuxer and decoder allow, no audio. The core keeps its
/// own frame timing: the render surface presents on the host's schedule,
/// and the untimed and latency-hack modes left the output unconfigured
/// under it (the first frame never reached the surface).
///
/// The engine's log goes beside the FIFO the daemon named, in the daemon's
/// private runtime directory; a FIFO path with no directory means no log,
/// never a log under `/tmp`.
pub fn engine_options(codec: &str, video: &std::path::Path) -> Vec<(&'static str, String)> {
    let mut options = vec![
        ("vo", "libmpv".into()),
        // Software decoding on purpose: the picture is a phone's, which the
        // CPU decodes with time to spare, and a hardware surface the OpenGL
        // render cannot show is a black window with no error.
        ("hwdec", "no".into()),
        ("ao", "null".into()),
        ("cache", "no".into()),
        ("demuxer", "lavf".into()),
        ("demuxer-lavf-format", codec.into()),
        // Never `fflags=+nobuffer` here: on a FIFO, which cannot be read
        // twice, it makes lavf discard the packets it consumed while
        // probing (a second of them, the key frame included), and the
        // decoder then starts on a frame whose references it never saw.
        // Measured offline: 68 missing-reference errors with it, none
        // without. The probe is kept to the first unit instead.
        ("demuxer-lavf-o", "flags=+low_delay".into()),
        ("demuxer-lavf-analyzeduration", "0.02".into()),
        ("demuxer-lavf-probesize", "32".into()),
        ("demuxer-readahead-secs", "0".into()),
        ("vd-lavc-threads", "1".into()),
        ("vd-lavc-o", "flags=+low_delay".into()),
        // The stream carries no timestamps: timing by frame rate, as mpv
        // itself advises for it, and every frame shown as soon as it is
        // decoded rather than at a clock the stream cannot keep.
        ("container-fps-override", "60".into()),
        ("correct-pts", "no".into()),
        ("untimed", "yes".into()),
        ("keep-open", "no".into()),
        ("idle", "yes".into()),
        // A still phone sends ten frames a second, not sixty: never pause to
        // fill a cache that a live stream cannot fill.
        ("cache-pause", "no".into()),
        ("cache-pause-initial", "no".into()),
        // The picture fills the surface whatever its shape: the window is
        // the compositor's to size, and a band would only hide the phone.
        ("keepaspect", "no".into()),
    ];
    // The engine's own log, complete, beside the FIFOs: the one place that
    // says what the demuxer and the decoder did with each unit.
    if let Some(dir) = video.parent().filter(|dir| dir.is_absolute()) {
        let log = dir.join(format!("mirror-window-{}.log", std::process::id()));
        options.push(("log-file", log.to_string_lossy().into_owned()));
    }
    options
}

#[cfg(test)]
mod probe {
    /// Feeds the synthetic sample through a FIFO into the engine with the
    /// window's options but no picture (`vo=null`), and reads what the core
    /// reports: the demuxer and decoder half of the window, without Qt.
    #[test]
    #[ignore]
    fn the_engine_decodes_the_fifo_without_a_window() {
        let sample = std::env::var("MIRROR_SAMPLE").expect("MIRROR_SAMPLE");
        let fifo =
            std::env::temp_dir().join(format!("magnetita-probe-{}.video", std::process::id()));
        let _ = std::fs::remove_file(&fifo);
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap();
        let feed = fifo.clone();
        let sample_path = sample.clone();
        std::thread::spawn(move || {
            let bytes = std::fs::read(&sample_path).unwrap();
            let mut out = std::fs::OpenOptions::new().write(true).open(&feed).unwrap();
            use std::io::Write;
            for chunk in bytes.chunks(4096) {
                if out.write_all(chunk).is_err() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            // Keep the writer open so the stream looks live.
            std::thread::sleep(std::time::Duration::from_secs(6));
        });
        let mut options = super::engine_options("hevc", &fifo);
        for (name, value) in options.iter_mut() {
            if *name == "vo" {
                *value = "null".into();
            }
        }
        let borrowed: Vec<(&str, &str)> = options.iter().map(|(n, v)| (*n, v.as_str())).collect();
        let engine = fluorita_engine::instance::Instance::new(&borrowed).unwrap();
        let client = engine.client().unwrap();
        engine
            .command("loadfile", &[fifo.to_str().unwrap(), "replace"])
            .unwrap();
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let time = client.get_property::<f64>("time-pos").unwrap_or(-1.0);
            let width = client.get_property::<i64>("video-params/w").unwrap_or(-1);
            let vo = client
                .get_property::<bool>("vo-configured")
                .unwrap_or(false);
            let idle = client.get_property::<bool>("core-idle").unwrap_or(false);
            let paused = client.get_property::<bool>("pause").unwrap_or(false);
            eprintln!("probe: time={time:.2} width={width} vo={vo} idle={idle} pause={paused}");
        }
        let _ = std::fs::remove_file(&fifo);
    }
}

#[cfg(test)]
mod tests {
    use super::parse_link;

    #[test]
    fn a_link_line_carries_the_reason_and_the_input_state() {
        let link = parse_link("failed|||version-mismatch|");
        assert_eq!(
            (link.state.as_str(), link.reason.as_str()),
            ("failed", "version-mismatch")
        );
        assert!(!link.input_off);
        let link = parse_link("streaming|/run/x.video|1080 2400||off");
        assert_eq!(
            (link.width, link.height, link.input_off),
            (1080, 2400, true)
        );
        // An older daemon's three fields.
        assert_eq!(parse_link("idle||").reason, "");
    }
}
