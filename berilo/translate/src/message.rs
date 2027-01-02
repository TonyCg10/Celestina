//! What passes between Berilo and the script that translates a page: the commands it is sent, and its two reports, read strictly and bounded.

use serde::Deserialize;
use serde_json::json;

use crate::{
    page::Found,
    queue::{BATCH_MAX, BLOCK_MAX},
    Block,
};

/// The most blocks of one report.
const BLOCKS_MAX: usize = 500;
/// The script cuts at 64 and 4096 UTF-16 units, each at most 3 bytes.
const LANG_MAX: usize = 64 * 3;
const SAMPLE_MAX: usize = 4096 * 3;

/// What Berilo asks of the page. `run` names one translation of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command<'a> {
    /// Say the language again, in the page's own text.
    Check,
    Take {
        run: u32,
    },
    Put {
        run: u32,
        block: u32,
        text: &'a str,
    },
    Restore {
        run: u32,
    },
}

/// The text to send the script, as JSON.
pub fn text(command: Command<'_>) -> String {
    match command {
        Command::Check => json!({"op": "check"}),
        Command::Take { run } => json!({"op": "take", "run": run}),
        Command::Put { run, block, text } => {
            json!({"op": "put", "run": run, "block": block, "text": text})
        }
        Command::Restore { run } => json!({"op": "restore", "run": run}),
    }
    .to_string()
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Raw {
    Language {
        lang: Option<String>,
        sample: String,
    },
    Blocks {
        run: u32,
        blocks: Vec<(u32, String)>,
        more: bool,
    },
}

/// What the script reports: the renderer's word over a page's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    /// The page's `lang` and the start of its text.
    Language {
        lang: Option<String>,
        sample: String,
    },
    Blocks {
        run: u32,
        found: Found,
    },
}

impl Report {
    /// Anything over a bound, or with a block's number twice, is nothing.
    pub fn parse(word: &str) -> Option<Self> {
        if word.len() > BATCH_MAX {
            return None;
        }
        match serde_json::from_str(word).ok()? {
            Raw::Language { lang, sample } => {
                let fits = lang.as_ref().is_none_or(|lang| lang.len() <= LANG_MAX)
                    && sample.len() <= SAMPLE_MAX;
                fits.then_some(Self::Language { lang, sample })
            }
            Raw::Blocks { run, blocks, more } => {
                let fits = blocks.len() <= BLOCKS_MAX
                    && blocks.iter().all(|(_, text)| text.len() <= BLOCK_MAX)
                    && blocks.is_sorted_by(|a, b| a.0 < b.0);
                let blocks = blocks.into_iter().map(|(id, text)| Block { id, text });
                fits.then(|| Self::Blocks {
                    run,
                    found: Found {
                        blocks: blocks.collect(),
                        markup: true,
                        more,
                    },
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn only_the_two_reports_are_taken() {
        assert_eq!(
            Report::parse(r#"{"kind":"language","lang":null,"sample":"Hi"}"#),
            Some(Report::Language {
                lang: None,
                sample: "Hi".to_owned()
            })
        );
        let given =
            Report::parse(r#"{"kind":"blocks","run":3,"blocks":[[1,"a"],[2,"b"]],"more":true}"#);
        assert!(
            matches!(given, Some(Report::Blocks { run: 3, .. })),
            "{given:?}"
        );
        let Some(Report::Blocks { found, .. }) = given else {
            return;
        };
        assert!(found.more && found.markup);
        assert_eq!(
            found.blocks.iter().map(|b| b.id).collect::<Vec<_>>(),
            [1, 2]
        );
        for other in [
            "",
            "language",
            r#"{"kind":"language","sample":"a","more":1}"#,
            r#"{"kind":"language","lang":1,"sample":"a"}"#,
            r#"{"kind":"blocks","run":-1,"blocks":[],"more":false}"#,
            r#"{"kind":"blocks","run":1,"blocks":[[1,"a"],[1,"b"]],"more":false}"#,
            r#"{"kind":"blocks","run":1,"blocks":[[1,"a","b"]],"more":false}"#,
            r#"{"kind":"blocks","run":1,"blocks":[]}"#,
            r#"{"kind":"put","run":1,"block":1,"text":"a"}"#,
        ] {
            assert_eq!(Report::parse(other), None, "{other}");
        }
    }

    #[test]
    fn a_report_over_a_bound_is_dropped() {
        let sample = |n: usize| {
            Report::parse(
                &json!({"kind": "language", "lang": "en", "sample": "a".repeat(n)}).to_string(),
            )
        };
        assert!(sample(SAMPLE_MAX).is_some() && sample(SAMPLE_MAX + 1).is_none());
        let blocks = |count: usize, size: usize| {
            let blocks: Vec<_> = (0..count).map(|id| json!([id, "a".repeat(size)])).collect();
            Report::parse(
                &json!({"kind": "blocks", "run": 1, "blocks": blocks, "more": false}).to_string(),
            )
        };
        assert!(blocks(1, BLOCK_MAX).is_some() && blocks(1, BLOCK_MAX + 1).is_none());
        assert!(blocks(BLOCKS_MAX, 1).is_some() && blocks(BLOCKS_MAX + 1, 1).is_none());
        assert!(blocks(20, BLOCK_MAX).is_none());
    }

    #[test]
    fn a_translation_goes_as_one_string() -> Result<(), serde_json::Error> {
        let hostile = "\"}<img src=x onerror=alert(1)>\u{2028}\\";
        let put = Command::Put {
            run: 1,
            block: 2,
            text: hostile,
        };
        let sent: Value = serde_json::from_str(&text(put))?;
        assert_eq!(
            sent,
            json!({"op": "put", "run": 1, "block": 2, "text": hostile})
        );
        Ok(())
    }
}
