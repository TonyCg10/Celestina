//! What the helper says on stdout (JSON lines), what the window answers on
//! its stdin, and how pkexec's own failures map to an outcome.

use serde::{Deserialize, Serialize};

/// The phase of a transaction a progress line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Refresh,
    Download,
    Verify,
    Install,
    Remove,
    Hooks,
    Other,
}

/// libalpm's questions the window answers. Import-key is never asked: the
/// helper answers it "no" and logs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    /// Pick one provider: the answer is an index into `choices`.
    Provider,
    /// Replace one package with another: yes or no.
    ReplacePackage,
    /// Remove a conflicting package: yes or no.
    ConflictRemoval,
    /// Delete a corrupted package file and retry: yes or no.
    CorruptedPackage,
    /// Install a package listed in IgnorePkg: yes or no.
    InstallIgnored,
    /// Remove packages that other packages hold back: yes or no.
    RemoveHeld,
}

/// One line the helper prints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    Progress {
        stage: Stage,
        package: String,
        done: u32,
        total: u32,
        bytes: u64,
    },
    Log {
        line: String,
    },
    /// `subjects` are the package names the question is about, in the order
    /// libalpm gives them; `choices` is empty for yes/no kinds.
    Question {
        id: u32,
        kind: QuestionKind,
        subjects: Vec<String>,
        choices: Vec<String>,
    },
    Result {
        outcome: Outcome,
    },
}

/// How an operation ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Outcome {
    Done,
    /// pkexec found no authentication agent.
    NoAgent,
    /// Dismissed or not authorised.
    Denied,
    Cancelled,
    /// `db.lck` is held: another pacman runs.
    Locked,
    /// The sync databases lack the target or a download answered 404:
    /// the window offers "upgrade and install".
    NeedsUpgrade,
    Conflict {
        files: Vec<String>,
    },
    Protected {
        names: Vec<String>,
    },
    Failed {
        message: String,
    },
    /// The request was outside the helper's grammar.
    Refused,
}

impl Outcome {
    /// What pkexec's own exit status means. `None` when the status is not
    /// pkexec's: the helper's exit codes avoid 126 and 127.
    #[must_use]
    pub fn from_pkexec(status: Option<i32>, stderr: &str) -> Option<Self> {
        match status {
            Some(126) => Some(Self::Denied),
            Some(127) => {
                let text = stderr.to_ascii_lowercase();
                if text.contains("no authentication agent") {
                    Some(Self::NoAgent)
                } else {
                    Some(Self::Failed {
                        message: stderr.trim().chars().take(512).collect(),
                    })
                }
            }
            _ => None,
        }
    }
}

/// The window's reply to a [`Event::Question`]: `choice` is the index of the
/// chosen provider, or 1 for yes and 0 for no.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub id: u32,
    pub choice: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_one_json_line_each() {
        let events = vec![
            Event::Progress {
                stage: Stage::Download,
                package: "gtk3".into(),
                done: 2,
                total: 9,
                bytes: 4096,
            },
            Event::Log {
                line: "warning".into(),
            },
            Event::Question {
                id: 1,
                kind: QuestionKind::Provider,
                subjects: vec!["jack".into()],
                choices: vec!["jack2".into(), "pipewire-jack".into()],
            },
            Event::Result {
                outcome: Outcome::Conflict {
                    files: vec!["/usr/bin/x".into()],
                },
            },
            Event::Result {
                outcome: Outcome::Done,
            },
        ];
        for event in events {
            let line = serde_json::to_string(&event).expect("serialise");
            assert!(!line.contains('\n'));
            assert_eq!(serde_json::from_str::<Event>(&line).expect("parse"), event);
        }
        assert_eq!(
            serde_json::to_string(&Event::Result {
                outcome: Outcome::NeedsUpgrade
            })
            .expect("serialise"),
            r#"{"event":"result","outcome":{"kind":"needs-upgrade"}}"#
        );
    }

    #[test]
    fn from_pkexec_table() {
        let agent = "Error executing command as another user: No authentication agent found.";
        assert_eq!(Outcome::from_pkexec(Some(126), ""), Some(Outcome::Denied));
        assert_eq!(
            Outcome::from_pkexec(Some(127), agent),
            Some(Outcome::NoAgent)
        );
        assert!(matches!(
            Outcome::from_pkexec(Some(127), "pkexec: command not found"),
            Some(Outcome::Failed { .. })
        ));
        assert_eq!(Outcome::from_pkexec(Some(0), ""), None);
        assert_eq!(Outcome::from_pkexec(Some(1), "boom"), None);
        assert_eq!(Outcome::from_pkexec(None, ""), None);
    }
}
