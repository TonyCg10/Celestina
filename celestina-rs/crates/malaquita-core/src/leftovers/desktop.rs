//! What a `.desktop` file says of its application: name, window class and program.

/// Programs that launch other programs: their name says nothing of the application.
const LAUNCHERS: [&str; 12] = [
    "env",
    "sh",
    "bash",
    "flatpak",
    "python",
    "python3",
    "java",
    "node",
    "electron",
    "gtk-launch",
    "systemd-run",
    "wine",
];

/// Longest value kept.
const MAX_VALUE: usize = 256;

/// One desktop entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopEntry {
    /// The file name without `.desktop`.
    pub id: String,
    pub name: Option<String>,
    pub wm_class: Option<String>,
    /// The program of `Exec`, without its folder.
    pub program: Option<String>,
    /// `Icon`: a theme name or an absolute path.
    pub icon: Option<String>,
}

/// Reads the `[Desktop Entry]` group of the file called `id.desktop`.
#[must_use]
pub fn parse_desktop(id: &str, text: &str) -> DesktopEntry {
    let mut entry = DesktopEntry {
        id: id.to_owned(),
        name: None,
        wm_class: None,
        program: None,
        icon: None,
    };
    let mut main = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| main) else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() || value.len() > MAX_VALUE {
            continue;
        }
        match key.trim() {
            "Name" => entry.name = Some(value.to_owned()),
            "StartupWMClass" => entry.wm_class = Some(value.to_owned()),
            "Exec" => entry.program = program(value),
            "Icon" => entry.icon = Some(value.to_owned()),
            _ => {}
        }
    }
    entry
}

/// The first word of `exec` that is a program of the application's own.
fn program(exec: &str) -> Option<String> {
    let word = exec
        .split_whitespace()
        .map(|w| w.trim_matches('"'))
        .find(|w| !w.contains('=') && !w.starts_with('-') && w.rsplit('/').next() != Some("env"))?;
    let name = word.rsplit('/').next()?;
    (!name.is_empty() && !LAUNCHERS.contains(&name)).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_group_gives_name_class_and_program() {
        let entry = parse_desktop(
            "zen",
            "[Desktop Entry]\nName=Zen Browser\nStartupWMClass=zen\nExec=env A=1 /opt/zen/zen %u\nIcon=zen\n[Desktop Action x]\nName=Other\n",
        );
        assert_eq!(entry.name.as_deref(), Some("Zen Browser"));
        assert_eq!(entry.wm_class.as_deref(), Some("zen"));
        assert_eq!(entry.program.as_deref(), Some("zen"));
        assert_eq!(entry.icon.as_deref(), Some("zen"));
    }

    #[test]
    fn a_launcher_is_not_the_application() {
        assert_eq!(program("flatpak run org.x.X"), None);
        assert_eq!(program("sh -c foo"), None);
        assert_eq!(program("\"/usr/bin/gimp\" %F").as_deref(), Some("gimp"));
    }
}
