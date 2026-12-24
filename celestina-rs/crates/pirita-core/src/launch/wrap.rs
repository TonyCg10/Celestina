//! The command line of a launch: the Wine command for the file type, a
//! virtual desktop, and the wrappers around it (gamescope, gamemoderun,
//! mangohud) in that order; and the shell-word splitting of the person's
//! argument strings.

use std::ffi::OsString;
use std::path::Path;

use crate::settings::Effective;

use super::{HostTools, Warning};

/// Splits `text` as a POSIX shell splits words: blanks separate, single
/// quotes keep everything, double quotes keep all but `\"` and `\\`, a
/// backslash outside quotes escapes the next character. `None` for an
/// unbalanced quote.
pub fn split_words(text: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        other => word.push(other),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            escaped @ ('"' | '\\') => word.push(escaped),
                            other => {
                                word.push('\\');
                                word.push(other);
                            }
                        },
                        other => word.push(other),
                    }
                }
            }
            '\\' => {
                in_word = true;
                if let Some(next) = chars.next() {
                    word.push(next);
                }
            }
            other => {
                in_word = true;
                word.push(other);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Some(words)
}

/// `split_words`, or a plain split on blanks with a warning when a quote is
/// left open, so a typo never stops a game from starting.
pub(crate) fn words_or_warn(
    text: &str,
    what: &'static str,
    warnings: &mut Vec<Warning>,
) -> Vec<String> {
    split_words(text).unwrap_or_else(|| {
        warnings.push(Warning::UnbalancedQuotes(what));
        text.split_whitespace().map(str::to_owned).collect()
    })
}

/// The Wine command that opens `exe` with `args`: `start /wait /unix` for a
/// program, `msiexec /i` for an installer package, `cmd /c` for a batch
/// file, `start /unix` (no wait: the shortcut's target may detach) for a
/// shortcut; inside `explorer /desktop=` when a virtual desktop is on.
pub(crate) fn wine_command(
    wine: &Path,
    exe: &Path,
    args: Vec<String>,
    desktop: Option<(&str, (u16, u16))>,
) -> Vec<OsString> {
    let mut argv: Vec<OsString> = vec![wine.into()];
    if let Some((name, (width, height))) = desktop {
        argv.push("explorer".into());
        argv.push(format!("/desktop={name},{width}x{height}").into());
        argv.push(exe.into());
        argv.extend(args.into_iter().map(OsString::from));
        return argv;
    }
    let extension = exe
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "msi" => argv.extend(["msiexec".into(), "/i".into()]),
        "bat" => argv.extend(["cmd".into(), "/c".into()]),
        "lnk" => argv.extend(["start".into(), "/unix".into()]),
        _ => argv.extend(["start".into(), "/wait".into(), "/unix".into()]),
    }
    argv.push(exe.into());
    argv.extend(args.into_iter().map(OsString::from));
    argv
}

/// `gamescope` and its options up to `--`; each number only when above 0.
pub(crate) fn gamescope_args(
    gamescope: &Path,
    e: &Effective,
    warnings: &mut Vec<Warning>,
) -> Vec<OsString> {
    let g = &e.gamescope;
    let mut argv: Vec<OsString> = vec![gamescope.into()];
    let mut number = |flag: &str, value: u16| {
        if value > 0 {
            argv.push(flag.into());
            argv.push(value.to_string().into());
        }
    };
    number("-w", g.game.0);
    number("-h", g.game.1);
    number("-W", g.window.0);
    number("-H", g.window.1);
    number("-r", g.fps);
    number("-o", g.fps_unfocused);
    if e.fsr {
        argv.extend([
            "-F".into(),
            "fsr".into(),
            "--fsr-sharpness".into(),
            e.fsr_sharpness.to_string().into(),
        ]);
    }
    if g.integer_scaling {
        argv.extend(["-S".into(), "integer".into()]);
    }
    if g.borderless {
        argv.push("-b".into());
    }
    if e.mangohud {
        argv.push("--mangoapp".into());
    }
    argv.extend(
        words_or_warn(&g.extra, "gamescope", warnings)
            .into_iter()
            .map(OsString::from),
    );
    if g.fullscreen {
        argv.push("-f".into());
    }
    argv.push("--".into());
    argv
}

/// The wrappers in order: `gamescope … --`, `gamemoderun`, `mangohud`
/// (only without gamescope, which takes `--mangoapp` instead), and how many
/// of their words are gamescope's, which runs outside the sandbox. A wrapper
/// asked for and missing from the host is skipped with a warning.
pub(crate) fn wrappers(
    e: &Effective,
    tools: &HostTools,
    warnings: &mut Vec<Warning>,
) -> (Vec<OsString>, usize) {
    let mut argv = Vec::new();
    let gamescope = e.gamescope.on.then_some(()).and_then(|()| {
        let found = tools.gamescope.as_deref();
        if found.is_none() {
            warnings.push(Warning::MissingTool("gamescope"));
        }
        found
    });
    if let Some(path) = gamescope {
        argv.extend(gamescope_args(path, e, warnings));
    }
    let outside = argv.len();
    if e.gamemode {
        match &tools.gamemoderun {
            Some(path) => argv.push(path.into()),
            None => warnings.push(Warning::MissingTool("gamemoderun")),
        }
    }
    if e.mangohud && gamescope.is_none() {
        match &tools.mangohud {
            Some(path) => argv.push(path.into()),
            None => warnings.push(Warning::MissingTool("mangohud")),
        }
    }
    (argv, outside)
}
