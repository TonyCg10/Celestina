//! What a binding of the niri configuration does, in the product's words: the
//! one owner of those descriptions, for the keymap card and the overview's
//! Shortcuts tab (CEL-D-033).
//!
//! The configuration and the desktop entries are text from outside the
//! program. The configuration arrives already bounded
//! (`celestina_shell::keybinds`); an application's name is cut here to the same
//! bound. The words themselves live in [`crate::copy`]; nothing here turns a
//! token the shell does not know into prose.

use std::collections::HashMap;

use celestina_core::desktop_entry::{self, DesktopEntry, Locale};
use celestina_shell::bounded::bounded;
use celestina_shell::keybinds::{Bind, MAX_LABEL_UNITS};

use crate::{copy, providers::keybinds::KeybindsUnavailable};

/// The program whose entries name another application: its own name answers
/// nothing, only the id after `run` does.
const FLATPAK: &str = "flatpak";

/// The names of the session's applications, by what a binding can call them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppNames {
    /// By desktop-file id without its `.desktop`.
    by_id: HashMap<String, String>,
    /// By the basename of the program the entry's `Exec` starts.
    by_program: HashMap<String, String>,
}

impl AppNames {
    /// The names of `entries` in the person's locale, as the launcher shows
    /// them. An entry without a name answers nothing; of two that run the same
    /// program, the first listed does.
    #[must_use]
    pub fn from_entries(entries: &[DesktopEntry]) -> AppNames {
        AppNames::in_locale(entries, Locale::from_env().as_ref())
    }

    fn in_locale(entries: &[DesktopEntry], locale: Option<&Locale>) -> AppNames {
        let mut names = AppNames::default();
        for entry in entries {
            let name = locale
                .and_then(|locale| entry.localized_name(locale))
                .unwrap_or(&entry.name);
            let name = bounded(name.trim(), MAX_LABEL_UNITS);
            if name.is_empty() {
                continue;
            }
            if let Some(id) = entry.id.strip_suffix(".desktop") {
                names.by_id.insert(id.to_owned(), name.clone());
            }
            let argv = desktop_entry::exec_argv(entry);
            let program = argv
                .as_ref()
                .and_then(|argv| argv.first())
                .and_then(|program| program.rsplit('/').next())
                .filter(|program| !program.is_empty() && *program != FLATPAK);
            if let Some(program) = program {
                names.by_program.entry(program.to_owned()).or_insert(name);
            }
        }
        names
    }

    /// The application a binding starts by running `program`: the entry of
    /// that id, else one whose command runs it.
    #[must_use]
    pub fn name_of(&self, program: &str) -> Option<&str> {
        self.by_id
            .get(program)
            .or_else(|| self.by_program.get(program))
            .map(String::as_str)
    }

    /// The application `flatpak run <id>` starts.
    #[must_use]
    pub fn flatpak(&self, id: &str) -> Option<&str> {
        self.by_id.get(id).map(String::as_str)
    }
}

/// The line shown in place of the bindings when the configuration could not
/// be read.
#[must_use]
pub fn unavailable_note(why: KeybindsUnavailable) -> &'static str {
    match why {
        KeybindsUnavailable::Missing => copy::SHORTCUTS_MISSING,
        KeybindsUnavailable::Unreadable => copy::SHORTCUTS_UNREADABLE,
        KeybindsUnavailable::TooLarge => copy::SHORTCUTS_TOO_LARGE,
        KeybindsUnavailable::Invalid => copy::SHORTCUTS_INVALID,
    }
}

/// What a binding's row says it does, the first that applies: the owner's own
/// title; the shell's words for the action; for a `spawn`, "open" with the
/// application's name, or the program's; for a `spawn-sh` (and a `spawn` that
/// names no program), "run a command"; otherwise niri's raw action token,
/// which is the config's word, not prose.
#[must_use]
pub fn bind_label(bind: &Bind, apps: &AppNames) -> String {
    if let Some(title) = &bind.title {
        return title.clone();
    }
    if let Some(phrase) = phrase(bind) {
        return phrase;
    }
    match (bind.action.as_str(), bind.program.as_deref()) {
        ("spawn", Some(program)) => {
            copy::shortcuts_open_program(spawned(bind, program, apps).unwrap_or(program))
        }
        ("spawn" | "spawn-sh", _) => copy::SHORTCUTS_RUN_COMMAND.to_owned(),
        (action, _) => action.to_owned(),
    }
}

/// The shell's words for the bind's action, when it has them.
fn phrase(bind: &Bind) -> Option<String> {
    let argument = bind.args.first().map(String::as_str);
    let step = argument.and_then(percent_step);
    match bind.action.as_str() {
        "set-column-width" => Some(match step {
            Some((grows, percent)) => copy::bind_column_width_step(grows, percent),
            None => copy::BIND_SET_COLUMN_WIDTH.to_owned(),
        }),
        "set-window-height" => Some(match step {
            Some((grows, percent)) => copy::bind_window_height_step(grows, percent),
            None => copy::BIND_SET_WINDOW_HEIGHT.to_owned(),
        }),
        "enter-binding-mode" => argument.map(|mode| copy::bind_enter_mode(&mode_name(mode))),
        action => copy::bind_phrase(action).map(str::to_owned),
    }
}

/// A signed percentage such as `+10%`: whether it grows, and its number as
/// written. `None` for anything else.
fn percent_step(argument: &str) -> Option<(bool, &str)> {
    let (grows, rest) = match argument.strip_prefix('+') {
        Some(rest) => (true, rest),
        None => (false, argument.strip_prefix('-')?),
    };
    let number = rest.strip_suffix('%')?;
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let well_formed = match number.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(number),
    };
    well_formed.then_some((grows, number))
}

/// The name of the application a `spawn` of `program` starts, when a desktop
/// entry answers it. `flatpak run <id>` asks for the application, not for
/// `flatpak`.
fn spawned<'a>(bind: &Bind, program: &str, apps: &'a AppNames) -> Option<&'a str> {
    if program != FLATPAK {
        return apps.name_of(program);
    }
    match bind.args.as_slice() {
        [_, run, id, ..] if run == "run" => apps.flatpak(id),
        _ => None,
    }
}

/// The name a binding mode shows: the shell's for the modes it knows, else the
/// mode's own.
#[must_use]
pub fn mode_name(mode: &str) -> String {
    copy::keymap_mode_name(mode).unwrap_or(mode).to_owned()
}

/// A chord as its key chip writes it: each key's word, joined by a space.
#[must_use]
pub fn chord_label(chord: &str) -> String {
    let keys: Vec<&str> = chord
        .split('+')
        .filter(|key| !key.is_empty())
        .map(|key| copy::key_word(key).unwrap_or(key))
        .collect();
    if keys.is_empty() {
        chord.to_owned()
    } else {
        keys.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bind(title: Option<&str>, action: &str, args: &[&str]) -> Bind {
        Bind {
            chord: "X".to_owned(),
            title: title.map(str::to_owned),
            action: action.to_owned(),
            program: (action == "spawn")
                .then(|| args.first())
                .flatten()
                .and_then(|program| program.rsplit('/').next())
                .map(str::to_owned),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        }
    }

    fn entry(id: &str, name: &str, exec: &str) -> DesktopEntry {
        DesktopEntry {
            id: id.to_owned(),
            name: name.to_owned(),
            exec: exec.to_owned(),
            ..DesktopEntry::default()
        }
    }

    fn apps() -> AppNames {
        AppNames::from_entries(&[
            entry(
                "com.vscodium.codium.desktop",
                "VSCodium",
                "/usr/bin/flatpak run --branch=stable com.vscodium.codium @@u %U @@",
            ),
            entry(
                "com.shellyorg.shelly.desktop",
                "Shelly",
                "/usr/bin/shelly-ui %u",
            ),
            entry("org.celestina.Grafita.desktop", "Grafita", "grafita %u"),
            entry("kitty.desktop", "kitty terminal", "kitty"),
        ])
    }

    fn label(action: &str, args: &[&str]) -> String {
        bind_label(&bind(None, action, args), &apps())
    }

    #[test]
    fn the_title_wins_over_everything() {
        for (action, args) in [
            ("spawn", &["kitty"][..]),
            ("spawn-sh", &["true"][..]),
            ("set-column-width", &["+10%"][..]),
            ("magnify-in", &[][..]),
            ("quit", &[][..]),
            ("", &[][..]),
        ] {
            assert_eq!(
                bind_label(&bind(Some("My own title"), action, args), &apps()),
                "My own title",
                "{action}"
            );
        }
    }

    #[test]
    fn a_spawn_is_answered_by_the_entry_of_its_name() {
        assert_eq!(
            label("spawn", &["kitty"]),
            copy::shortcuts_open_program("kitty terminal")
        );
    }

    #[test]
    fn a_spawn_is_answered_by_the_entry_that_runs_the_program() {
        for (program, name) in [
            ("shelly-ui", "Shelly"),
            ("/usr/bin/shelly-ui", "Shelly"),
            ("grafita", "Grafita"),
            ("/opt/bin/grafita", "Grafita"),
        ] {
            assert_eq!(
                label("spawn", &[program]),
                copy::shortcuts_open_program(name),
                "{program}"
            );
        }
    }

    #[test]
    fn the_entry_of_that_name_comes_before_one_that_runs_it() {
        let apps = AppNames::from_entries(&[
            entry("web-app.desktop", "A web page", "chromium --app=x"),
            entry(
                "chromium.desktop",
                "Chromium",
                "/usr/lib/chromium/chromium %U",
            ),
            entry("other.desktop", "Another page", "chromium --app=y"),
        ]);
        assert_eq!(apps.name_of("chromium"), Some("Chromium"));
        let apps = AppNames::from_entries(&[
            entry("first.desktop", "First", "tool --one"),
            entry("second.desktop", "Second", "tool --two"),
        ]);
        assert_eq!(apps.name_of("tool"), Some("First"), "the first listed");
    }

    #[test]
    fn a_flatpak_run_is_answered_by_the_entry_of_the_application() {
        let args = ["flatpak", "run", "com.vscodium.codium"];
        assert_eq!(
            label("spawn", &args),
            copy::shortcuts_open_program("VSCodium")
        );
        assert_eq!(
            label("spawn", &["/usr/bin/flatpak", "run", "com.vscodium.codium"]),
            copy::shortcuts_open_program("VSCodium")
        );
        assert_eq!(apps().flatpak("com.vscodium.codium"), Some("VSCodium"));
        assert_eq!(apps().flatpak("org.example.Absent"), None);
    }

    #[test]
    fn a_flatpak_entry_does_not_answer_for_flatpak_itself() {
        assert_eq!(apps().name_of("flatpak"), None);
        for args in [
            &["flatpak", "run", "org.example.Absent"][..],
            &["flatpak", "update"][..],
            &["flatpak", "run"][..],
        ] {
            assert_eq!(
                label("spawn", args),
                copy::shortcuts_open_program("flatpak"),
                "{args:?}"
            );
        }
    }

    #[test]
    fn an_unresolved_spawn_names_the_program() {
        assert_eq!(
            label("spawn", &["/opt/tools/blackout-toggle", "OUT-1"]),
            copy::shortcuts_open_program("blackout-toggle")
        );
        assert_eq!(
            bind_label(&bind(None, "spawn", &["kitty"]), &AppNames::default()),
            copy::shortcuts_open_program("kitty")
        );
        assert_eq!(label("spawn", &[]), copy::SHORTCUTS_RUN_COMMAND);
        assert_eq!(label("spawn-sh", &["x | y"]), copy::SHORTCUTS_RUN_COMMAND);
    }

    #[test]
    fn an_entry_without_a_name_answers_nothing_and_a_long_name_is_cut() {
        let apps = AppNames::from_entries(&[
            entry("blank.desktop", "  ", "blank"),
            entry("long.desktop", &"n".repeat(10_000), "long"),
            entry("bare.desktop", "No command", ""),
        ]);
        assert_eq!(apps.name_of("blank"), None);
        assert_eq!(apps.name_of("long").map(str::len), Some(MAX_LABEL_UNITS));
        assert_eq!(apps.name_of("bare"), Some("No command"));
    }

    #[test]
    fn a_name_is_the_one_of_the_persons_locale_as_the_launcher_shows_it() {
        let mut files = entry("files.desktop", "Files", "files");
        files.name_l10n = vec![("es".to_owned(), "Localized name".to_owned())];
        let files = [files];
        let spanish = AppNames::in_locale(&files, Locale::parse("es_ES.UTF-8").as_ref());
        assert_eq!(spanish.name_of("files"), Some("Localized name"));
        let other = AppNames::in_locale(&files, Locale::parse("de_DE.UTF-8").as_ref());
        assert_eq!(other.name_of("files"), Some("Files"));
        assert_eq!(
            AppNames::in_locale(&files, None).name_of("files"),
            Some("Files")
        );
    }

    #[test]
    fn a_size_change_reads_its_signed_percentage() {
        assert_eq!(
            label("set-column-width", &["+10%"]),
            copy::bind_column_width_step(true, "10")
        );
        assert_eq!(
            label("set-column-width", &["-12.5%"]),
            copy::bind_column_width_step(false, "12.5")
        );
        assert_eq!(
            label("set-window-height", &["+5%"]),
            copy::bind_window_height_step(true, "5")
        );
        assert_eq!(
            label("set-window-height", &["-5%"]),
            copy::bind_window_height_step(false, "5")
        );
    }

    #[test]
    fn any_other_size_argument_names_the_change_alone() {
        for arg in [
            "800",
            "50%",
            "+800",
            "-10",
            "+%",
            "-%",
            "+a%",
            "+1.%",
            "+.5%",
            "+1.2.3%",
            "++1%",
            "+ 1%",
            "+10%%",
            "+\u{0661}%",
            "",
            "%",
        ] {
            assert_eq!(
                label("set-column-width", &[arg]),
                copy::BIND_SET_COLUMN_WIDTH,
                "{arg:?}"
            );
            assert_eq!(
                label("set-window-height", &[arg]),
                copy::BIND_SET_WINDOW_HEIGHT,
                "{arg:?}"
            );
        }
        assert_eq!(label("set-column-width", &[]), copy::BIND_SET_COLUMN_WIDTH);
    }

    #[test]
    fn entering_a_mode_names_that_mode() {
        assert_eq!(
            label("enter-binding-mode", &["zoom"]),
            copy::bind_enter_mode(&mode_name("zoom"))
        );
        assert_eq!(
            label("enter-binding-mode", &["games"]),
            copy::bind_enter_mode("games")
        );
        assert_eq!(label("enter-binding-mode", &[]), "enter-binding-mode");
    }

    #[test]
    fn an_action_outside_the_table_keeps_its_raw_token() {
        for action in ["focus-column-left", "quit", "exit-binding-mode", "toString"] {
            assert_eq!(label(action, &[]), action);
        }
    }

    #[test]
    fn a_key_without_a_word_is_written_as_it_is() {
        assert_eq!(chord_label("Q"), "Q");
        assert_eq!(
            chord_label("Mod+Shift+F12"),
            format!("Mod {} F12", chord_label("Shift"))
        );
        assert_eq!(chord_label("left"), "left", "only the exact name");
        assert_eq!(chord_label("+"), "+", "nothing to take apart");
    }

    #[test]
    fn an_unknown_mode_shows_its_own_name() {
        assert_eq!(mode_name("games"), "games");
    }
}
