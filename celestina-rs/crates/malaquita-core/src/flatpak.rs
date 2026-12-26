//! Flatpak text: `flatpak list`, `remote-ls`, install progress lines,
//! `remote-info --show-metadata` permissions and the unused-runtime dry run.
//! Pure: nothing here spawns a process.

use celestina_core::text::bounded;
use celestina_updates::Package;

/// Most rows any one parser keeps; the text comes from a child process.
pub const MAX_ROWS: usize = 5000;
const FIELD_LIMIT: usize = 128;
/// Most bytes of `--show-metadata` text read.
const MAX_METADATA: usize = 64 * 1024;

/// Where a Flatpak installation lives; picks the flag every command gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installation {
    System,
    User,
    Named(String),
}

impl Installation {
    /// A named installation (from `flatpak --installations`); `None` when the
    /// name could not be a safe argv value.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let ok = !name.is_empty()
            && name.len() <= 64
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
        ok.then(|| Self::Named(name.to_owned()))
    }

    /// The flag that selects this installation.
    #[must_use]
    pub fn flag(&self) -> String {
        match self {
            Self::System => "--system".to_owned(),
            Self::User => "--user".to_owned(),
            Self::Named(name) => format!("--installation={name}"),
        }
    }
}

/// What the runner writes to the dry run's stdin when flatpak asks to proceed.
pub const DRY_RUN_ANSWER: &str = "n\n";

/// The unused-runtime dry run: no `-y`, no `--noninteractive`, so flatpak
/// prints its list and asks; the runner answers [`DRY_RUN_ANSWER`].
#[must_use]
pub fn dry_run_argv(installation: &Installation) -> Vec<String> {
    ["flatpak", "uninstall", "--unused"]
        .iter()
        .map(|part| (*part).to_owned())
        .chain([installation.flag()])
        .collect()
}

/// The command that removes the refs the dry run listed.
#[must_use]
pub fn remove_refs_argv(installation: &Installation, refs: &[Ref]) -> Vec<String> {
    let mut argv: Vec<String> = ["flatpak", "uninstall", "--noninteractive", "-y"]
        .iter()
        .map(|part| (*part).to_owned())
        .collect();
    argv.push(installation.flag());
    argv.extend(refs.iter().map(Ref::to_arg));
    argv
}

/// An application or runtime reference as flatpak prints it in a plan.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ref {
    pub id: String,
    pub branch: String,
}

impl Ref {
    /// `id//branch`: any architecture, this branch.
    #[must_use]
    pub fn to_arg(&self) -> String {
        format!("{}//{}", self.id, self.branch)
    }
}

/// One row of `flatpak list --columns=application,name,version,origin,installation`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub version: String,
    pub origin: String,
    pub installation: String,
}

#[must_use]
pub fn parse_list(text: &str) -> Vec<InstalledApp> {
    text.lines()
        .filter_map(|line| {
            let mut cols = line.split('\t').map(str::trim);
            let id = cols.next().filter(|id| valid_id(id))?;
            let mut next = || bounded(cols.next().unwrap_or(""), FIELD_LIMIT);
            Some(InstalledApp {
                id: id.to_owned(),
                name: next(),
                version: next(),
                origin: next(),
                installation: next(),
            })
        })
        .take(MAX_ROWS)
        .collect()
}

/// The `(application id, installation)` pairs of `flatpak list --app
/// --columns=application,installation`, run with `LC_ALL=C`.
#[must_use]
pub fn parse_installed_pairs(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let mut cols = line.split('\t').map(str::trim);
            let id = cols.next().filter(|id| valid_id(id))?;
            let installation = bounded(cols.next().unwrap_or(""), FIELD_LIMIT);
            Some((id.to_owned(), installation))
        })
        .take(MAX_ROWS)
        .collect()
}

/// One row of `flatpak remote-ls --app --columns=application,arch,branch,version,name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteApp {
    pub id: String,
    pub arch: String,
    pub branch: String,
    pub version: String,
    pub name: String,
}

#[must_use]
pub fn parse_remote_ls(text: &str) -> Vec<RemoteApp> {
    text.lines()
        .filter_map(|line| {
            let mut cols = line.split('\t').map(str::trim);
            let id = cols.next().filter(|id| valid_id(id))?;
            if id.ends_with(".Locale") || id.ends_with(".Debug") {
                return None;
            }
            let mut next = || bounded(cols.next().unwrap_or(""), FIELD_LIMIT);
            Some(RemoteApp {
                id: id.to_owned(),
                arch: next(),
                branch: next(),
                version: next(),
                name: next(),
            })
        })
        .take(MAX_ROWS)
        .collect()
}

/// Pending Flatpak updates: the shell's rule, not a second copy of it.
#[must_use]
pub fn parse_updates(updates_text: &str, installed_text: &str) -> Vec<Package> {
    celestina_updates::parse_flatpak(updates_text, installed_text)
}

/// `flatpak list --runtime --columns=ref,size,installation`: the size of each
/// `id/arch/branch` in bytes (flatpak prints decimal units).
#[must_use]
pub fn parse_ref_sizes(text: &str) -> Vec<(String, u64)> {
    text.lines()
        .filter_map(|line| {
            let mut cols = line.split('\t').map(str::trim);
            let reference = cols.next().filter(|r| r.split('/').count() == 3)?;
            let size = parse_size(cols.next()?)?;
            Some((reference.to_owned(), size))
        })
        .take(MAX_ROWS)
        .collect()
}

/// `671.2 MB` / `19.8 kB` / `512 bytes` into bytes; decimal multiples.
#[must_use]
pub fn parse_size(text: &str) -> Option<u64> {
    let mut parts = text.split_whitespace();
    let number = parts.next()?;
    let unit = parts.next().unwrap_or("bytes");
    let multiplier: u64 = match unit {
        "bytes" | "byte" | "B" => 1,
        "kB" | "KB" => 1_000,
        "MB" => 1_000_000,
        "GB" => 1_000_000_000,
        "TB" => 1_000_000_000_000,
        _ => return None,
    };
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let whole: u64 = whole.parse().ok()?;
    let digits = fraction.get(..fraction.len().min(3))?;
    let scale = 10_u64.pow(u32::try_from(digits.len()).ok()?);
    let fraction: u64 = if digits.is_empty() {
        0
    } else {
        digits.parse().ok()?
    };
    whole
        .checked_mul(multiplier)?
        .checked_add(fraction.checked_mul(multiplier)? / scale)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 255
        && id.contains('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// What a flatpak operation is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Install,
    Update,
    Uninstall,
}

/// One line of `flatpak install|update|uninstall --noninteractive -y` output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlatpakEvent {
    Progress {
        op: Op,
        done: u32,
        total: u32,
        percent: Option<u8>,
    },
    Complete,
    Error(String),
    Log(String),
}

/// Reads one output line. Flatpak redraws its bar with `\r`; only the last
/// redraw counts. `None` for a blank line.
#[must_use]
pub fn parse_progress(line: &str) -> Option<FlatpakEvent> {
    let line = line
        .rsplit('\r')
        .find(|part| !part.trim().is_empty())?
        .trim();
    let line = bounded(line, 512);
    if let Some(message) = line
        .strip_prefix("error:")
        .or_else(|| line.strip_prefix("Error:"))
    {
        return Some(FlatpakEvent::Error(message.trim().to_owned()));
    }
    if line.ends_with("complete.") {
        return Some(FlatpakEvent::Complete);
    }
    let (verb, rest) = line
        .split_once(|c: char| c.is_whitespace() || c == '…')
        .unwrap_or((line.as_str(), ""));
    let op = match verb.trim_end_matches("...") {
        "Installing" => Op::Install,
        "Updating" => Op::Update,
        "Uninstalling" => Op::Uninstall,
        _ => return Some(FlatpakEvent::Log(line)),
    };
    let (mut done, mut total) = (0, 0);
    let mut percent = None;
    for token in rest.split_whitespace() {
        let token = token.trim_matches('…');
        if let Some((a, b)) = token.split_once('/') {
            if let (Ok(a), Ok(b)) = (a.parse(), b.trim_end_matches("...").parse()) {
                (done, total) = (a, b);
            }
        } else if let Some(p) = token.strip_suffix('%') {
            percent = p.parse::<u8>().ok().filter(|p| *p <= 100);
        }
    }
    Some(FlatpakEvent::Progress {
        op,
        done,
        total,
        percent,
    })
}

/// The permissions a card shows, from the app's metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions {
    pub network: bool,
    pub sockets: Vec<String>,
    pub devices: Vec<String>,
    /// `home`, `host`, `xdg-download:ro`...
    pub filesystems: Vec<String>,
    pub session_bus: Vec<String>,
    pub system_bus: Vec<String>,
}

impl Permissions {
    /// Whether the app reaches the person's files beyond its own sandbox.
    #[must_use]
    pub fn broad_files(&self) -> bool {
        self.filesystems.iter().any(|f| {
            let path = f.split(':').next().unwrap_or("");
            matches!(path, "home" | "host" | "host-os" | "host-etc") && !f.ends_with(":ro")
        })
    }
}

/// Reads the `[Context]` and bus-policy groups of a metadata keyfile.
#[must_use]
pub fn parse_permissions(metadata: &str) -> Permissions {
    let mut out = Permissions::default();
    let mut group = "";
    let metadata = &metadata[..floor_boundary(metadata, MAX_METADATA)];
    for line in metadata.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            group = name;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match group {
            "Context" => match key {
                "shared" => out.network = split_list(value).iter().any(|v| v == "network"),
                "sockets" => out.sockets = split_list(value),
                "devices" => out.devices = split_list(value),
                "filesystems" => out.filesystems = split_list(value),
                _ => {}
            },
            "Session Bus Policy" if matches!(value, "talk" | "own") => {
                push_bounded(&mut out.session_bus, key);
            }
            "System Bus Policy" if matches!(value, "talk" | "own") => {
                push_bounded(&mut out.system_bus, key);
            }
            _ => {}
        }
    }
    out
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|v| !v.is_empty() && !v.starts_with('!'))
        .take(64)
        .map(|v| bounded(v, FIELD_LIMIT))
        .collect()
}

fn push_bounded(list: &mut Vec<String>, name: &str) {
    if list.len() < 64 {
        list.push(bounded(name, FIELD_LIMIT));
    }
}

fn floor_boundary(text: &str, mut at: usize) -> usize {
    at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The refs a `flatpak uninstall --unused` dry run lists. `None`: the output
/// is not a plan this parser knows (other language, other layout), so the
/// cleanup row stays off and says it could not be worked out. `Some(vec![])`:
/// flatpak says nothing is unused. The caller runs the command with
/// `LC_ALL=C`.
#[must_use]
pub fn parse_unused_dry_run(stdout: &str) -> Option<Vec<Ref>> {
    if stdout.contains("Nothing unused to uninstall") {
        return Some(Vec::new());
    }
    let mut refs = Vec::new();
    let mut saw_header = false;
    for line in stdout.lines() {
        let trimmed = line.trim();
        let mut tokens = trimmed.split_whitespace();
        let first = tokens.next().unwrap_or("");
        if first == "ID" && trimmed.contains("Branch") {
            saw_header = true;
            continue;
        }
        let is_row = first
            .strip_suffix('.')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if !is_row {
            continue;
        }
        let mut rest = tokens.filter(|t| !(t.starts_with('[') && t.ends_with(']')));
        let (id, branch) = (rest.next()?, rest.next()?);
        if !valid_id(id) || branch.len() > 64 || refs.len() >= MAX_ROWS {
            return None;
        }
        refs.push(Ref {
            id: id.to_owned(),
            branch: branch.to_owned(),
        });
    }
    (saw_header && !refs.is_empty()).then_some(refs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_pairs_read_id_and_installation() {
        let text = "org.mozilla.firefox\tsystem\nmd.obsidian.Obsidian\tuser\nnot an id\tuser\n";
        assert_eq!(
            parse_installed_pairs(text),
            [
                ("org.mozilla.firefox".to_owned(), "system".to_owned()),
                ("md.obsidian.Obsidian".to_owned(), "user".to_owned()),
            ]
        );
    }

    const LIST: &str = include_str!("../tests/fixtures/flatpak-list.txt");
    const RUNTIMES: &str = include_str!("../tests/fixtures/flatpak-runtimes.txt");

    const PLAN: &str = "\
Info: applications using the extension org.gnome.Platform.Locale//50:
   com.usebottles.bottles

        ID                                             Branch    Op
 1. [✗] org.freedesktop.Platform.GL.default            25.08     r
 2. [✗] org.freedesktop.Platform                       25.08     r
 3. [✗] org.gnome.Platform.Locale                      49        r

Proceed with these changes to the system installation? [Y/n]: ";

    #[test]
    fn unused_dry_run_parses_or_none() {
        let refs = parse_unused_dry_run(PLAN).expect("plan parses");
        assert_eq!(refs.len(), 3);
        assert_eq!(
            refs[0],
            Ref {
                id: "org.freedesktop.Platform.GL.default".into(),
                branch: "25.08".into()
            }
        );
        assert_eq!(
            refs[0].to_arg(),
            "org.freedesktop.Platform.GL.default//25.08"
        );
        assert_eq!(
            parse_unused_dry_run("Nothing unused to uninstall\n"),
            Some(vec![])
        );
        assert_eq!(parse_unused_dry_run("Nada que desinstalar\n"), None);
        assert_eq!(parse_unused_dry_run(""), None);
        let broken = PLAN.replace("org.freedesktop.Platform  ", "not an id!!");
        assert_eq!(parse_unused_dry_run(&broken), None);
    }

    #[test]
    fn unused_dry_run_never_proceeds() {
        for installation in [
            Installation::System,
            Installation::User,
            Installation::Named("extra".into()),
        ] {
            let argv = dry_run_argv(&installation);
            assert_eq!(&argv[..3], ["flatpak", "uninstall", "--unused"]);
            for forbidden in ["-y", "--assumeyes", "--noninteractive", "--no-interaction"] {
                assert!(
                    !argv.iter().any(|a| a == forbidden),
                    "{forbidden} in {argv:?}"
                );
            }
        }
        assert_eq!(DRY_RUN_ANSWER, "n\n");
        assert!(remove_refs_argv(&Installation::User, &[]).contains(&"-y".to_owned()));
    }

    #[test]
    fn installation_names_are_checked() {
        assert!(Installation::named("extra-disk").is_some());
        assert!(Installation::named("a b").is_none());
        assert!(Installation::named("").is_none());
    }

    #[test]
    fn list_reads_recorded_rows() {
        let apps = parse_list(LIST);
        assert!(apps.len() >= 5);
        assert_eq!(apps[0].id, "app.twintaillauncher.ttl");
        assert_eq!(apps[0].version, "2.5.5");
        assert_eq!(apps[0].installation, "system");
    }

    #[test]
    fn runtime_sizes_are_decimal_bytes() {
        let sizes = parse_ref_sizes(RUNTIMES);
        assert!(sizes
            .iter()
            .any(|(r, s)| r == "org.freedesktop.Platform/x86_64/25.08" && *s == 671_200_000));
        assert_eq!(parse_size("19.8 MB"), Some(19_800_000));
        assert_eq!(parse_size("512 bytes"), Some(512));
        assert_eq!(parse_size("1.5 GB"), Some(1_500_000_000));
        assert_eq!(parse_size("x MB"), None);
        assert_eq!(parse_size("3 parsecs"), None);
    }

    #[test]
    fn remote_ls_skips_locale_and_debug() {
        let text =
            "org.a.App\tx86_64\tstable\t1.0\tApp\norg.a.App.Locale\tx86_64\tstable\t\t\n\tx86_64\n";
        let rows = parse_remote_ls(text);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "App");
    }

    #[test]
    fn progress_lines_become_events() {
        assert_eq!(
            parse_progress("Installing 2/5… ████▌      45%  3.1 MB/s"),
            Some(FlatpakEvent::Progress {
                op: Op::Install,
                done: 2,
                total: 5,
                percent: Some(45)
            })
        );
        assert_eq!(
            parse_progress("Updating 1/1…  10%\rUpdating 1/1…  80%"),
            Some(FlatpakEvent::Progress {
                op: Op::Update,
                done: 1,
                total: 1,
                percent: Some(80)
            })
        );
        assert_eq!(
            parse_progress("Uninstalling…"),
            Some(FlatpakEvent::Progress {
                op: Op::Uninstall,
                done: 0,
                total: 0,
                percent: None
            })
        );
        assert_eq!(
            parse_progress("Installation complete."),
            Some(FlatpakEvent::Complete)
        );
        assert_eq!(
            parse_progress("error: Nothing matches foo"),
            Some(FlatpakEvent::Error("Nothing matches foo".into()))
        );
        assert_eq!(parse_progress("   "), None);
        assert!(matches!(
            parse_progress("Warning: stuff"),
            Some(FlatpakEvent::Log(_))
        ));
    }

    #[test]
    fn permissions_summary_reads_context_and_buses() {
        let meta = "[Application]\nname=org.a.App\n\n[Context]\nshared=network;ipc;\nsockets=x11;wayland;!pulseaudio;\n\
devices=dri;\nfilesystems=home;xdg-download:ro;\n\n[Session Bus Policy]\norg.freedesktop.Notifications=talk\norg.x.Y=none\n";
        let p = parse_permissions(meta);
        assert!(p.network);
        assert_eq!(p.sockets, ["x11", "wayland"]);
        assert_eq!(p.devices, ["dri"]);
        assert_eq!(p.session_bus, ["org.freedesktop.Notifications"]);
        assert!(p.broad_files());
        assert!(!parse_permissions("[Context]\nfilesystems=home:ro;\n").broad_files());
        assert_eq!(parse_permissions(""), Permissions::default());
    }
}
