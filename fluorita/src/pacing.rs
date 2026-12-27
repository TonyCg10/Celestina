//! The frame pacing overlay of the stage (Ctrl+Shift+P) and its report
//! (Ctrl+Shift+S), ported from the Qt player: what it records, says and writes.

use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

use celestina_app::{Key, View, ViewCx};
use celestina_media::media_chrome::{CAPSULE_HEIGHT, INSET};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::type_scale;
use celestina_ui::view;
use fluorita_core::{PacingCapture, PacingSample, Verdict};
use fluorita_engine::backend::FrameStats;

use crate::copy;

/// What the overlay shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub line: String,
    pub verdict: Verdict,
    /// The report's path, or why it was not written.
    pub report: Option<String>,
}

/// A recording of how frames arrive, while it is on.
#[derive(Default)]
pub struct Pacing {
    /// Read by the session thread every turn: whether to sample at all.
    on: Arc<AtomicBool>,
    capture: PacingCapture,
    started: Option<Instant>,
    report: Option<String>,
}

impl Pacing {
    /// The flag the session's host reads.
    pub fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.on)
    }

    pub fn capturing(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Starts a new recording, or stops the one running. A new one never
    /// continues the last: the numbers are rates over a span.
    pub fn toggle(&mut self, now: Instant) {
        let on = !self.capturing();
        self.report = None;
        if on {
            self.capture.clear();
            self.started = Some(now);
        }
        self.on.store(on, Ordering::Relaxed);
    }

    /// One reading from the session thread, taken at `now`.
    pub fn record(&mut self, stats: FrameStats, now: Instant) {
        if !self.capturing() {
            return;
        }
        let at = self.started.map_or(std::time::Duration::ZERO, |started| {
            now.saturating_duration_since(started)
        });
        self.capture.push(PacingSample {
            at,
            dropped: stats.dropped,
            delayed: stats.delayed,
            display_fps: stats.display_fps,
            vsync_jitter: stats.vsync_jitter,
        });
    }

    /// Writes the report as `pacing-STAMP.txt` in `dir` (the app's cache);
    /// the overlay's second line says where, or why not.
    pub fn write_report(&mut self, dir: Option<&Path>, source: Option<&Path>, stamp: u64) {
        let Some(dir) = dir.filter(|dir| std::fs::create_dir_all(dir).is_ok()) else {
            self.report = Some(copy::NO_REPORT_DIRECTORY.to_owned());
            return;
        };
        let path = dir.join(format!("pacing-{stamp}.txt"));
        let text = report(&self.capture, source);
        self.report = Some(
            match celestina_core::atomic_file::replace(&path, text.as_bytes()) {
                Ok(()) => path.to_string_lossy().into_owned(),
                Err(_) => copy::REPORT_NOT_WRITTEN.to_owned(),
            },
        );
    }

    /// The overlay while recording.
    pub fn shown(&self) -> Option<Shown> {
        if !self.capturing() {
            return None;
        }
        let summary = self.capture.summary();
        let verdict = Verdict::of(&summary);
        Some(Shown {
            line: copy::pacing_line(&summary, verdict),
            verdict,
            report: self.report.clone(),
        })
    }
}

/// The overlay: top left of the stage under its capsule, `scrim` card,
/// danger while dropping, warning while late.
pub fn view(shown: &Shown, cx: &ViewCx<'_>) -> View {
    let role = match shown.verdict {
        Verdict::Dropping => Role::Danger,
        Verdict::Delayed => Role::Warning,
        Verdict::TooEarly | Verdict::Smooth => Role::TextHi,
    };
    let style = |role| TextStyle {
        size: type_scale::BODY * cx.text_scale,
        weight: Weight::Mono,
        tabular: true,
        role,
    };
    let mut card = view::col(Key::named("fluorita-pacing"))
        .fill(Role::MediaScrim)
        .radius(cx.theme.radius_md)
        .padding_xy(cx.theme.spacing.md, cx.theme.spacing.sm)
        .gap(cx.theme.spacing.xs)
        .absolute(INSET, INSET + CAPSULE_HEIGHT + cx.theme.spacing.sm)
        .child(view::text(
            Key::named("fluorita-pacing-line"),
            &shown.line,
            style(role),
        ));
    if let Some(report) = &shown.report {
        card = card.child(view::text(
            Key::named("fluorita-pacing-report"),
            report,
            style(Role::TextLo),
        ));
    }
    card
}

/// Where reports land: the app's cache, as the Qt build's.
pub fn report_dir() -> Option<std::path::PathBuf> {
    Some(celestina_core::xdg::cache_home()?.join("fluorita"))
}

/// The report: the conclusion, then every reading. English: it is evidence
/// for a defect report, not something the window says.
fn report(capture: &PacingCapture, source: Option<&Path>) -> String {
    let summary = capture.summary();
    let verdict = Verdict::of(&summary);
    let unknown = || "unknown".to_owned();
    let mut out = String::from("fluorita frame pacing report\n\n");
    if let Some(source) = source {
        out.push_str(&format!("source\t{}\n", source.display()));
    }
    out.push_str(&format!("verdict\t{}\n", token(verdict)));
    out.push_str(&format!("samples\t{}\n", summary.samples));
    out.push_str(&format!(
        "span_seconds\t{:.1}\n",
        summary.span.as_secs_f64()
    ));
    out.push_str(&format!(
        "dropped_per_minute\t{:.2}\n",
        summary.dropped_per_minute
    ));
    out.push_str(&format!(
        "delayed_per_minute\t{:.2}\n",
        summary.delayed_per_minute
    ));
    out.push_str(&format!(
        "display_fps\t{}\n",
        summary
            .display_fps
            .map_or_else(unknown, |v| format!("{v:.2}"))
    ));
    out.push_str(&format!(
        "worst_vsync_jitter\t{}\n\n",
        summary
            .worst_jitter
            .map_or_else(unknown, |v| format!("{v:.4}"))
    ));
    out.push_str("at_seconds\tdropped\tdelayed\tdisplay_fps\tvsync_jitter\n");
    for sample in capture.samples() {
        let number = |v: Option<i64>| v.map_or_else(unknown, |v| v.to_string());
        let decimal = |v: Option<f64>| v.map_or_else(unknown, |v| format!("{v:.4}"));
        out.push_str(&format!(
            "{:.1}\t{}\t{}\t{}\t{}\n",
            sample.at.as_secs_f64(),
            number(sample.dropped),
            number(sample.delayed),
            decimal(sample.display_fps),
            decimal(sample.vsync_jitter),
        ));
    }
    out
}

const fn token(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::TooEarly => "too-early",
        Verdict::Smooth => "smooth",
        Verdict::Delayed => "delayed",
        Verdict::Dropping => "dropping",
    }
}
