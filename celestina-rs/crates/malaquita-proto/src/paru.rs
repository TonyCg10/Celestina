//! paru's sudo calls, the only privileged work an AUR operation may ask of
//! the session helper, and the bridge's lines between `paru-sudo` and the
//! window.
//!
//! paru runs `<sudo> pacman <long options…>`; M0 recorded the real call
//! (`pacman --upgrade --noconfirm --noconfirm -- <file>`, fixtures below).
//! Everything outside this grammar is refused, so a process that reaches the
//! bridge can ask for nothing else.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::request::{Name, Refused};
use crate::{MAX_NAMES, MAX_NAME_LEN};

/// One privileged step of an AUR operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SessionOp {
    /// `pacman --sync --asdeps --needed`: repository dependencies.
    InstallDeps { names: Vec<Name> },
    /// `pacman --upgrade [--asdeps] -- <files>`: packages paru built.
    InstallFiles { paths: Vec<PathBuf>, asdeps: bool },
    /// `pacman --database --asdeps|--asexplicit`.
    Mark { names: Vec<Name>, asdeps: bool },
    /// `pacman --remove --recursive --unneeded`: make dependencies paru
    /// installed for this build.
    RemoveMakeDeps { names: Vec<Name> },
    /// paru's `sudo -v` / `sudo -n true` keep-alive: answered, nothing done.
    Probe,
}

/// What a token of paru's argv means.
#[derive(PartialEq, Eq)]
enum Word {
    Operation(&'static str),
    Flag(&'static str),
    Operand(String),
}

fn refuse(text: &str) -> Refused {
    Refused::Unexpected(text.chars().take(MAX_NAME_LEN).collect())
}

/// Parses the arguments paru gave its sudo command.
///
/// # Errors
/// [`Refused`] for every shape outside the grammar.
pub fn parse_sudo_argv(argv: &[String]) -> Result<SessionOp, Refused> {
    let texts: Vec<&str> = argv.iter().map(String::as_str).collect();
    if matches!(texts.as_slice(), ["-v"] | ["-n", "true"]) {
        return Ok(SessionOp::Probe);
    }
    let (program, rest) = texts.split_first().ok_or(Refused::Empty)?;
    if *program != "pacman" {
        return Err(refuse(program));
    }
    let mut operation = None;
    let mut flags: Vec<&'static str> = Vec::new();
    let mut operands: Vec<String> = Vec::new();
    let mut literal = false;
    for text in rest {
        for word in words(text, literal)? {
            match word {
                Word::Operation(op) => {
                    if operation.replace(op).is_some() {
                        return Err(refuse(text));
                    }
                }
                Word::Flag(flag) => flags.push(flag),
                Word::Operand(operand) => operands.push(operand),
            }
        }
        if *text == "--" {
            literal = true;
        }
    }
    let op = operation.ok_or(Refused::Empty)?;
    if operands.len() > MAX_NAMES {
        return Err(Refused::TooManyNames(operands.len()));
    }
    let has = |flag: &str| flags.contains(&flag);
    let only = |allowed: &[&str]| -> Result<(), Refused> {
        flags
            .iter()
            .find(|f| !allowed.contains(f))
            .map_or(Ok(()), |f| Err(refuse(f)))
    };
    match op {
        "upgrade" => {
            only(&["asdeps", "noconfirm"])?;
            let paths = operands
                .iter()
                .map(|p| package_path(p))
                .collect::<Result<Vec<_>, _>>()?;
            if paths.is_empty() {
                return Err(Refused::MissingNames);
            }
            Ok(SessionOp::InstallFiles {
                paths,
                asdeps: has("asdeps"),
            })
        }
        "sync" => {
            only(&["asdeps", "needed", "noconfirm"])?;
            if !has("asdeps") {
                return Err(refuse("--sync without --asdeps"));
            }
            Ok(SessionOp::InstallDeps {
                names: names(&operands, true)?,
            })
        }
        "database" => {
            only(&["asdeps", "asexplicit", "noconfirm"])?;
            if has("asdeps") == has("asexplicit") {
                return Err(refuse(
                    "--database needs exactly one of --asdeps, --asexplicit",
                ));
            }
            Ok(SessionOp::Mark {
                names: names(&operands, false)?,
                asdeps: has("asdeps"),
            })
        }
        "remove" => {
            only(&["recursive", "unneeded", "noconfirm"])?;
            if !has("recursive") || !has("unneeded") {
                return Err(refuse("--remove without --recursive --unneeded"));
            }
            Ok(SessionOp::RemoveMakeDeps {
                names: names(&operands, false)?,
            })
        }
        _ => Err(refuse(op)),
    }
}

/// Splits one argv text into the words it carries: a long option, a cluster
/// of short options or an operand. Anything not on the allow list is refused
/// here (`--root`, `--dbpath`, `-y`, `-dd`, …).
fn words(text: &str, literal: bool) -> Result<Vec<Word>, Refused> {
    if literal || !text.starts_with('-') || text == "-" {
        return Ok(vec![Word::Operand(text.to_owned())]);
    }
    if text == "--" {
        return Ok(vec![]);
    }
    if let Some(long) = text.strip_prefix("--") {
        let word = match long {
            "upgrade" => Word::Operation("upgrade"),
            "sync" => Word::Operation("sync"),
            "database" => Word::Operation("database"),
            "remove" => Word::Operation("remove"),
            "asdeps" => Word::Flag("asdeps"),
            "asexplicit" => Word::Flag("asexplicit"),
            "needed" => Word::Flag("needed"),
            "noconfirm" => Word::Flag("noconfirm"),
            "recursive" => Word::Flag("recursive"),
            "unneeded" => Word::Flag("unneeded"),
            _ => return Err(refuse(text)),
        };
        return Ok(vec![word]);
    }
    text[1..]
        .chars()
        .map(|short| match short {
            'U' => Ok(Word::Operation("upgrade")),
            'S' => Ok(Word::Operation("sync")),
            'D' => Ok(Word::Operation("database")),
            'R' => Ok(Word::Operation("remove")),
            's' => Ok(Word::Flag("recursive")),
            'u' => Ok(Word::Flag("unneeded")),
            _ => Err(refuse(text)),
        })
        .collect()
}

/// A repository name may carry its `repo/` prefix; only the package counts.
fn names(operands: &[String], required: bool) -> Result<Vec<Name>, Refused> {
    if required && operands.is_empty() {
        return Err(Refused::MissingNames);
    }
    operands
        .iter()
        .map(|operand| Name::parse(strip_repo(operand)))
        .collect()
}

fn strip_repo(operand: &str) -> &str {
    match operand.split_once('/') {
        Some((repo, name))
            if !repo.is_empty()
                && repo
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') =>
        {
            name
        }
        _ => operand,
    }
}

fn package_path(text: &str) -> Result<PathBuf, Refused> {
    let ok = text.starts_with('/')
        && text.ends_with(".pkg.tar.zst")
        && text.len() <= 4096
        && !text.contains('\0');
    if ok {
        Ok(PathBuf::from(text))
    } else {
        Err(Refused::BadPath(text.chars().take(MAX_NAME_LEN).collect()))
    }
}

/// What `paru-sudo` sends over the bridge socket: its argv, one JSON line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeRequest {
    pub argv: Vec<String>,
}

/// What the bridge sends back, one JSON line each, until `Exit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub enum BridgeLine {
    Stdout { text: String },
    Stderr { text: String },
    Exit { code: i32 },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn name(text: &str) -> Name {
        Name::parse(text).expect("valid name")
    }

    /// The call M0 recorded from paru 2.2.1 with a logging `--sudo` shim.
    #[test]
    fn the_recorded_install_of_a_built_file() {
        let recorded = argv(
            "pacman --upgrade --noconfirm --noconfirm -- /home/u/.cache/paru/clone/xdg-ninja/xdg-ninja-0.2.0.2-3-any.pkg.tar.zst",
        );
        assert_eq!(
            parse_sudo_argv(&recorded),
            Ok(SessionOp::InstallFiles {
                paths: vec![PathBuf::from(
                    "/home/u/.cache/paru/clone/xdg-ninja/xdg-ninja-0.2.0.2-3-any.pkg.tar.zst"
                )],
                asdeps: false
            })
        );
    }

    /// Shapes M0 could not observe (every dependency was installed); they
    /// follow paru's argument builder and the short forms pacman accepts.
    #[test]
    fn accepts_the_dependency_shapes_in_long_and_short_form() {
        let pkg = "/a/b-1-1-any.pkg.tar.zst";
        let cases = vec![
            (
                "pacman --sync --asdeps --needed --noconfirm -- gtk3 extra/libx",
                SessionOp::InstallDeps {
                    names: vec![name("gtk3"), name("libx")],
                },
            ),
            (
                "pacman -S --asdeps --needed gtk3",
                SessionOp::InstallDeps {
                    names: vec![name("gtk3")],
                },
            ),
            (
                "pacman --database --asdeps a b",
                SessionOp::Mark {
                    names: vec![name("a"), name("b")],
                    asdeps: true,
                },
            ),
            (
                "pacman -D --asexplicit a",
                SessionOp::Mark {
                    names: vec![name("a")],
                    asdeps: false,
                },
            ),
            (
                "pacman --remove --recursive --unneeded --noconfirm -- cargo",
                SessionOp::RemoveMakeDeps {
                    names: vec![name("cargo")],
                },
            ),
            (
                "pacman -Rsu --noconfirm cargo",
                SessionOp::RemoveMakeDeps {
                    names: vec![name("cargo")],
                },
            ),
            ("-v", SessionOp::Probe),
            ("-n true", SessionOp::Probe),
        ];
        for (line, expected) in cases {
            assert_eq!(parse_sudo_argv(&argv(line)), Ok(expected), "{line}");
        }
        assert_eq!(
            parse_sudo_argv(&argv(&format!("pacman -U --asdeps {pkg}"))),
            Ok(SessionOp::InstallFiles {
                paths: vec![PathBuf::from(pkg)],
                asdeps: true
            })
        );
    }

    #[test]
    fn refuses_everything_else() {
        let refused = [
            "",
            "pacman",
            "pacman -Syu",
            "pacman -Sy --asdeps gtk3",
            "pacman -Rdd cargo",
            "pacman -Rns cargo",
            "pacman -R cargo",
            "pacman --remove --recursive cargo",
            "pacman --sync gtk3",
            "pacman --sync --asdeps --root /tmp gtk3",
            "pacman --upgrade --dbpath /tmp /a.pkg.tar.zst",
            "pacman --upgrade --config /tmp/x /a.pkg.tar.zst",
            "pacman --upgrade --overwrite * /a.pkg.tar.zst",
            "pacman --upgrade --force /a.pkg.tar.zst",
            "pacman --upgrade /a.pkg.tar.xz",
            "pacman --upgrade relative.pkg.tar.zst",
            "pacman --upgrade",
            "pacman --upgrade --sync /a.pkg.tar.zst",
            "pacman --database --asdeps --asexplicit a",
            "pacman --database a",
            "pacman --sync --asdeps -- --root",
            "pacman --sync --asdeps ../x",
            "sh -c id",
            "-n id",
            "-v extra",
        ];
        for line in refused {
            assert!(parse_sudo_argv(&argv(line)).is_err(), "{line:?}");
        }
        let long: Vec<String> = ["pacman", "--sync", "--asdeps", "--"]
            .iter()
            .map(|s| (*s).to_owned())
            .chain((0..501).map(|n| format!("p{n}")))
            .collect();
        assert_eq!(parse_sudo_argv(&long), Err(Refused::TooManyNames(501)));
    }

    #[test]
    fn session_ops_cannot_be_deserialised_with_a_bad_name() {
        assert!(
            serde_json::from_str::<SessionOp>(r#"{"op":"mark","names":["ok"],"asdeps":true}"#)
                .is_ok()
        );
        assert!(serde_json::from_str::<SessionOp>(
            r#"{"op":"mark","names":["--root"],"asdeps":true}"#
        )
        .is_err());
    }

    #[test]
    fn bridge_lines_round_trip() {
        let lines = vec![
            BridgeLine::Stdout {
                text: "installing".into(),
            },
            BridgeLine::Stderr {
                text: "warning".into(),
            },
            BridgeLine::Exit { code: 1 },
        ];
        for line in lines {
            let text = serde_json::to_string(&line).expect("serialise");
            assert_eq!(
                serde_json::from_str::<BridgeLine>(&text).expect("parse"),
                line
            );
        }
    }
}
