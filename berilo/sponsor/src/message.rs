//! What passes between Berilo and the skipping script: the commands it is sent and the closed set of words it reports.

use serde_json::json;

use crate::{Segment, VideoId};

/// Longer than any word the script says.
const REPORT_MAX: usize = 200;

/// What Berilo asks of the page.
#[derive(Clone, Copy, Debug)]
pub enum Command<'a> {
    /// Say the video again.
    Check,
    /// The stretches of this video to jump over.
    Skip(&'a VideoId, &'a [Segment]),
    /// Back to where the last jump began, and let it play.
    Undo,
    /// Forget every stretch.
    Stop,
}

/// The text to send the script, as JSON. Of the service's answer only checked
/// numbers go in it.
pub fn text(command: Command<'_>) -> String {
    match command {
        Command::Check => json!({"op": "check"}),
        Command::Undo => json!({"op": "undo"}),
        Command::Stop => json!({"op": "stop"}),
        Command::Skip(id, segments) => {
            let pairs: Vec<[f64; 2]> = segments.iter().map(|s| [s.start, s.end]).collect();
            json!({"op": "skip", "id": id.as_str(), "segments": pairs})
        }
    }
    .to_string()
}

/// What the script reports: the renderer's word, so a hint.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    /// The video on and its length in seconds.
    Video { id: String, duration: f64 },
    /// It jumped over so many seconds; `rect` is the video's place as
    /// fractions of the page: left, top, width, height.
    Skipped { seconds: u32, rect: [f64; 4] },
}

impl Report {
    pub fn parse(word: &str) -> Option<Self> {
        if word.len() > REPORT_MAX {
            return None;
        }
        match word.split(' ').collect::<Vec<_>>()[..] {
            ["video", id, duration] => {
                let duration = duration.parse::<f64>().ok()?;
                (duration.is_finite() && duration > 0.0).then(|| Self::Video {
                    id: id.to_owned(),
                    duration,
                })
            }
            ["skipped", seconds, x, y, w, h] => {
                let mut rect = [0.0f64; 4];
                for (slot, word) in rect.iter_mut().zip([x, y, w, h]) {
                    *slot = word.parse().ok().filter(|n: &f64| n.is_finite())?;
                }
                Some(Self::Skipped {
                    seconds: seconds.parse().ok()?,
                    rect,
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_closed_words_are_reports() {
        assert_eq!(
            Report::parse("video dQw4w9WgXcQ 212.5"),
            Some(Report::Video {
                id: "dQw4w9WgXcQ".into(),
                duration: 212.5
            })
        );
        assert_eq!(
            Report::parse("skipped 38 0 0.1 0.5 0.4"),
            Some(Report::Skipped {
                seconds: 38,
                rect: [0.0, 0.1, 0.5, 0.4]
            })
        );
        for other in [
            "",
            "video x NaN",
            "video x -1",
            "video x",
            "skipped -1 0 0 0 0",
            "skipped 1 0 0 inf 0",
            "skipped 1 0 0 0",
        ] {
            assert_eq!(Report::parse(other), None, "{other}");
        }
        assert_eq!(Report::parse(&"a".repeat(1 << 20)), None);
    }
}
