//! Wayland sessions, read from the text of a `*.desktop` file.

use crate::text::sanitize;

/// A session the user may start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub argv: Vec<String>,
    pub env: Vec<String>,
}

/// Parse one desktop entry; `None` when it is not a usable session.
pub fn parse(id: &str, desktop: &str) -> Option<Session> {
    let mut in_entry = false;
    let (mut name, mut exec, mut names) = (None, None, None);
    for line in desktop.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let (key, value) = line.split_once('=')?;
        match key.trim_end() {
            "Hidden" | "NoDisplay" if value.trim() == "true" => return None,
            "Name" => name = Some(value.trim_start()),
            "Exec" => exec = Some(value.trim_start()),
            "DesktopNames" => names = Some(value.trim_start()),
            _ => {}
        }
    }

    let name = sanitize(name?);
    if name.is_empty() {
        return None;
    }
    let argv = split_exec(exec?)?;
    let desktops: Vec<&str> = names
        .map(|n| {
            n.split(';')
                .filter(|d| !d.is_empty() && !d.chars().any(char::is_control))
                .collect()
        })
        .unwrap_or_default();

    let mut env = vec![
        "XDG_SESSION_TYPE=wayland".to_string(),
        format!(
            "XDG_SESSION_DESKTOP={}",
            desktops.first().copied().unwrap_or(id)
        ),
    ];
    if !desktops.is_empty() {
        env.push(format!("XDG_CURRENT_DESKTOP={}", desktops.join(":")));
    }
    Some(Session {
        id: id.to_string(),
        name,
        argv,
        env,
    })
}

/// greetd's `start_session` command: every element POSIX-single-quoted.
///
/// greetd joins `cmd` with spaces and runs it through `/bin/sh -c`, so an
/// element holding a space, a quote or a shell metacharacter would be split or
/// interpreted a second time. Inside single quotes nothing is special; an
/// embedded `'` becomes `'\''`. The session's own `argv` stays the parsed one.
pub fn shell_command(argv: &[String]) -> Vec<String> {
    argv.iter()
        .map(|arg| format!("'{}'", arg.replace('\'', "'\\''")))
        .collect()
}

/// Split an `Exec` value into arguments (Desktop Entry quoting). `None` for a
/// control character, any `%`, an unterminated quote or an empty command.
fn split_exec(exec: &str) -> Option<Vec<String>> {
    if exec.chars().any(|c| c.is_control() || c == '%') {
        return None;
    }
    let mut argv = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (false, ' ') => {
                if started {
                    argv.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            (false, '"') => {
                quoted = true;
                started = true;
            }
            (true, '"') => quoted = false,
            (true, '\\') => {
                let mut ahead = chars.clone();
                match ahead.next() {
                    Some(e @ ('"' | '`' | '$' | '\\')) => {
                        current.push(e);
                        chars = ahead;
                    }
                    _ => current.push('\\'),
                }
            }
            (_, other) => {
                current.push(other);
                started = true;
            }
        }
    }
    if quoted {
        return None;
    }
    if started {
        argv.push(current);
    }
    (!argv.is_empty()).then_some(argv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn niri_desktop_parses() {
        let text = "[Desktop Entry]\nName=niri\nComment=A scrollable-tiling Wayland compositor\nExec=niri-session\nType=Application\nDesktopNames=niri\n";
        let s = parse("niri", text).unwrap();
        assert_eq!(s.id, "niri");
        assert_eq!(s.name, "niri");
        assert_eq!(s.argv, ["niri-session"]);
        assert_eq!(
            s.env,
            [
                "XDG_SESSION_TYPE=wayland",
                "XDG_SESSION_DESKTOP=niri",
                "XDG_CURRENT_DESKTOP=niri"
            ]
        );
    }

    #[test]
    fn quoted_exec_is_split() {
        let text = "# c\n\n[Desktop Entry]\nName=Q\nName[es]=Otro\nExec=\"/opt/my wm/run\" --flag \"a \\\"b\\\" \\$c\"  plain\nDesktopNames=A;;B;\n";
        let s = parse("q", text).unwrap();
        assert_eq!(s.name, "Q");
        assert_eq!(s.argv, ["/opt/my wm/run", "--flag", "a \"b\" $c", "plain"]);
        assert_eq!(
            s.env,
            [
                "XDG_SESSION_TYPE=wayland",
                "XDG_SESSION_DESKTOP=A",
                "XDG_CURRENT_DESKTOP=A:B"
            ]
        );
        let no_names = parse("fallback", "[Desktop Entry]\nName=F\nExec=f\n").unwrap();
        assert_eq!(
            no_names.env,
            ["XDG_SESSION_TYPE=wayland", "XDG_SESSION_DESKTOP=fallback"]
        );
    }

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| (*p).to_owned()).collect()
    }

    #[test]
    fn exec_with_spaces_survives_greetds_shell() {
        assert_eq!(
            shell_command(&argv(&["sh", "-c", "dbus-run-session niri"])),
            ["'sh'", "'-c'", "'dbus-run-session niri'"]
        );
    }

    #[test]
    fn a_single_quote_is_escaped_for_the_shell() {
        assert_eq!(shell_command(&argv(&["it's"])), ["'it'\\''s'"]);
        assert_eq!(shell_command(&argv(&["'"])), ["''\\'''"]);
    }

    #[test]
    fn shell_metacharacters_are_quoted() {
        assert_eq!(
            shell_command(&argv(&[
                "$HOME/x", "a;b", "a|b", "`id`", "a&b", "a\\b", "*"
            ])),
            [
                "'$HOME/x'",
                "'a;b'",
                "'a|b'",
                "'`id`'",
                "'a&b'",
                "'a\\b'",
                "'*'"
            ]
        );
    }

    #[test]
    fn field_codes_hidden_and_garbage_are_skipped() {
        let base = |extra: &str| format!("[Desktop Entry]\nName=N\nExec=x\n{extra}");
        assert!(parse("a", &base("")).is_some());
        assert!(parse("a", &base("Hidden=true\n")).is_none());
        assert!(parse("a", &base("NoDisplay=true\n")).is_none());
        assert!(parse("a", "[Desktop Entry]\nName=N\nExec=x %U\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nName=N\nExec=x 100%%\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nName=N\nExec=\"x y\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nName=N\nExec=\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nName=N\nExec=x\u{1}y\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nExec=x\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nName=N\n").is_none());
        assert!(parse("a", "Name=N\nExec=x\n[Other]\nName=N\nExec=x\n").is_none());
        assert!(parse("a", "[Desktop Entry]\nName=\u{1b}\nExec=x\n").is_none());
        let late = "[Other]\nHidden=true\n[Desktop Entry]\nName=N\nExec=x\n";
        assert!(parse("a", late).is_some());
    }
}
