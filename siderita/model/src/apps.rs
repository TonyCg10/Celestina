//! Desktop-application discovery for the "Abrir con…" chooser and default-app
//! management.
//!
//! MIME classification and the default-app database are delegated to the
//! desktop's own `xdg-mime` (integration via freedesktop, not a reimplemented
//! shared-mime-info), while the candidate-app list comes from the suite's one
//! application scan, `celestina_core::desktop_entry::scan`. Everything here
//! blocks — processes and a walk of every application directory — and runs on
//! a worker thread.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use celestina_core::activation::{self, ActivationError, ActivationName, HAND_OFF_TIMEOUT};

use celestina_core::{desktop_entry, CancellationToken};

use crate::copy;

/// A launchable desktop application: its `.desktop` id and display name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesktopApp {
    /// The `.desktop` file name, e.g. `firefox.desktop` — the id `xdg-mime` and
    /// the launch expect.
    pub id: String,
    /// The user-facing `Name=`.
    pub name: String,
}

/// The most desktop-file ids one chooser scan reads. A desktop has a few
/// hundred; the bound is what keeps a directory stuffed with entries from
/// turning "Abrir con…" into a long read.
const MAX_ENTRIES: usize = 4096;

/// What the "Abrir con…" chooser offers for one file.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Choices {
    /// The file's MIME type, as the desktop classifies it.
    pub mime: String,
    /// The visible applications that declare it, sorted by name.
    pub apps: Vec<DesktopApp>,
    /// Which of them is the current default, if any is.
    pub default_index: Option<usize>,
}

/// Everything the chooser needs for `path`, or `None` when its type cannot be
/// classified. Runs `xdg-mime` twice and reads every `.desktop` file on the
/// system, so it belongs on a worker thread: run on the window's own
/// thread, a FIFO named `x.desktop` froze the window for good.
pub fn choices_for(path: &Path) -> Option<Choices> {
    let mime = detect_mime(path)?;
    let mut apps = apps_for_mime(&mime, &CancellationToken::new()).unwrap_or_default();
    let default = default_app_id(&mime);
    if let Some(id) = &default {
        keep_default(&desktop_entry::application_search_dirs(), &mut apps, id);
    }
    let default_index = default.and_then(|id| apps.iter().position(|app| app.id == id));
    Some(Choices {
        mime,
        apps,
        default_index,
    })
}

/// Lists the default application even when its entry is hidden from menus
/// (`NoDisplay`), as Malaquita's `AppImage` entry is: left out, the chooser
/// preselects another installer and offers no way back.
fn keep_default(dirs: &[PathBuf], apps: &mut Vec<DesktopApp>, id: &str) {
    if apps.iter().any(|app| app.id == id) {
        return;
    }
    if let Some(entry) = desktop_entry::find(dirs, id) {
        apps.insert(
            0,
            DesktopApp {
                id: entry.id,
                name: entry.name,
            },
        );
    }
}

/// The visible applications that declare support for `mime`, sorted by name.
///
/// The walk is `celestina_core::desktop_entry::scan`'s — one shadowing rule
/// for the whole suite (a user `.desktop` shadows a system one of the same
/// id, whether or not it reads), every file read bounded and only when it is a
/// regular file — and "visible" is the entry's own `is_listable`.
pub fn apps_for_mime(
    mime: &str,
    cancellation: &CancellationToken,
) -> Result<Vec<DesktopApp>, desktop_entry::ScanCancelled> {
    apps_in(
        &desktop_entry::application_search_dirs(),
        mime,
        cancellation,
    )
}

/// [`apps_for_mime`] over the given application directories.
fn apps_in(
    dirs: &[std::path::PathBuf],
    mime: &str,
    cancellation: &CancellationToken,
) -> Result<Vec<DesktopApp>, desktop_entry::ScanCancelled> {
    let scanned = desktop_entry::scan(dirs, cancellation, MAX_ENTRIES)?;
    let mut apps: Vec<DesktopApp> = scanned
        .entries
        .into_iter()
        .filter(|entry| entry.is_listable() && entry.handles(mime))
        .map(|entry| DesktopApp {
            id: entry.id,
            name: entry.name,
        })
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    Ok(apps)
}

/// shared-mime-info's type for `*.AppImage` files.
pub const APPIMAGE_MIME: &str = "application/vnd.appimage";

/// Whether `path`'s name makes it an `AppImage`.
pub fn is_appimage(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("appimage"))
}

/// Opens an `AppImage` with the application registered for [`APPIMAGE_MIME`], else
/// with the desktop's default. `xdg-open` alone reads the bytes, takes it for a
/// plain executable and opens nothing. Blocks: worker threads only.
pub fn open_appimage(path: &Path) -> Result<(), String> {
    match default_app_id(APPIMAGE_MIME) {
        Some(id) => launch_with(&id, path),
        None => crate::shell::open_with_default(path),
    }
}

/// Classifies `path`'s MIME type: by name for an `AppImage`, else via
/// `xdg-mime query filetype`, the desktop's
/// own database. Returns `None` if the tool is missing or gives nothing.
pub fn detect_mime(path: &Path) -> Option<String> {
    if is_appimage(path) {
        return Some(APPIMAGE_MIME.to_owned());
    }
    let output = Command::new("xdg-mime")
        .args(["query", "filetype"])
        .arg(path.as_os_str())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mime = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!mime.is_empty()).then_some(mime)
}

/// The default application id registered for `mime`, via `xdg-mime query
/// default`, or `None` if there is none.
pub fn default_app_id(mime: &str) -> Option<String> {
    let output = Command::new("xdg-mime")
        .args(["query", "default", mime])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let id = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!id.is_empty()).then_some(id)
}

/// The most bytes read of a shared-mime-info type file.
const MIME_FILE_BYTES: u64 = 64 * 1024;

/// A content type as the portal may send it: `type/subtype` of plain
/// characters, at most 255 bytes, neither part starting with a dot (so it
/// names a file under shared-mime-info's root and nothing outside).
pub fn valid_content_type(content_type: &str) -> bool {
    let part_ok = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
    };
    content_type.len() <= 255
        && content_type
            .split_once('/')
            .is_some_and(|(kind, subtype)| part_ok(kind) && part_ok(subtype))
}

/// What `content_type` is called, from shared-mime-info: its Spanish comment,
/// else the untagged (English) one. Reads a file: worker threads only.
pub fn mime_description(content_type: &str) -> Option<String> {
    mime_description_in(Path::new("/usr/share/mime"), content_type)
}

/// [`mime_description`] under another `root`.
pub fn mime_description_in(root: &Path, content_type: &str) -> Option<String> {
    use std::io::Read;

    if !valid_content_type(content_type) {
        return None;
    }
    let file = std::fs::File::open(root.join(format!("{content_type}.xml"))).ok()?;
    let mut bytes = Vec::new();
    file.take(MIME_FILE_BYTES).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let (mut spanish, mut untagged) = (None, None);
    let mut rest: &str = &text;
    while let Some(at) = rest.find("<comment") {
        rest = &rest[at + "<comment".len()..];
        let Some(open_end) = rest.find('>') else {
            break;
        };
        let attrs = &rest[..open_end];
        let body_from = open_end + 1;
        let Some(close) = rest[body_from..].find("</comment>") else {
            break;
        };
        let body = &rest[body_from..body_from + close];
        if attrs.is_empty() {
            untagged.get_or_insert(body);
        } else if attrs.starts_with(char::is_whitespace) && attrs.contains("xml:lang=\"es\"") {
            spanish.get_or_insert(body);
        }
        rest = &rest[body_from + close..];
    }
    let found = crate::recent::unescape(spanish.or(untagged)?);
    let found = found.trim();
    (!found.is_empty()).then(|| found.to_owned())
}

/// Registers `id` as the default application for `mime` via `xdg-mime default`.
pub fn set_default_app(mime: &str, id: &str) -> Result<(), String> {
    let status = Command::new("xdg-mime")
        .args(["default", id, mime])
        .status()
        .map_err(|error| copy::xdg_mime_failed(&error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(copy::XDG_MIME_REFUSED.to_owned())
    }
}

/// Launches `path` with the application `id`: its `.desktop` entry is found in
/// the same directories the chooser scans (`id` with or without `.desktop`: the
/// Hematita hand-off passes it bare), `Exec` is expanded for that file
/// (`desktop_entry::launch_argv`) and started under `setsid -f`, detached and
/// reaped on a throwaway thread.
pub fn launch_with(id: &str, path: &Path) -> Result<(), String> {
    launch_in(&desktop_entry::application_search_dirs(), id, path)
}

fn launch_in(dirs: &[PathBuf], id: &str, path: &Path) -> Result<(), String> {
    start(&launch_for(dirs, id, path)?)
}

fn launch_for(dirs: &[PathBuf], id: &str, path: &Path) -> Result<desktop_entry::Launch, String> {
    let file_id = if id.ends_with(".desktop") {
        id.to_owned()
    } else {
        format!("{id}.desktop")
    };
    let entry = desktop_entry::find(dirs, &file_id).ok_or_else(|| copy::unknown_application(id))?;
    desktop_entry::launch_argv(&entry, &[path.to_path_buf()])
        .ok_or_else(|| copy::application_without_program(&entry.name))
}

fn start(launch: &desktop_entry::Launch) -> Result<(), String> {
    let mut command = Command::new("setsid");
    command
        .arg("-f")
        .args(&launch.argv)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(cwd) = &launch.cwd {
        command.current_dir(cwd);
    }
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(copy::missing_launcher("setsid"))
        }
        Err(error) => Err(copy::open_failed(&error.to_string())),
    }
}

/// Starts `malaquita --search <content_type>`, detached as an application is.
pub fn search_store(content_type: &str) -> Result<(), String> {
    start(&desktop_entry::Launch {
        argv: ["malaquita", "--search", content_type]
            .map(std::ffi::OsString::from)
            .to_vec(),
        cwd: None,
    })
}

/// Grafita, Fluorita, Calcita and Hematita, as Siderita reaches a running
/// instance.
pub use celestina_core::activation::{CALCITA, FLUORITA, GRAFITA, HEMATITA};

/// Opens `paths` in the application that owns `name`, on a worker thread:
/// through the bus when an instance is running (one window, a new tab or
/// view there), else by `spawn`, which hands the program the same paths so
/// the new instance opens them itself. `done` hears the outcome on that
/// worker; it posts whatever the window should learn.
pub fn open_in(
    name: ActivationName,
    paths: Vec<PathBuf>,
    spawn: impl FnOnce(&[PathBuf]) -> Result<(), String> + Send + 'static,
    done: impl FnOnce(Result<(), OpenFailure>) + Send + 'static,
) {
    let worker = std::thread::Builder::new()
        .name("siderita-open-in".to_owned())
        .spawn(move || {
            let answer = activation::open_in(name, &paths, HAND_OFF_TIMEOUT);
            done(settle(name, answer, || spawn(&paths)));
        });
    if let Err(error) = worker {
        eprintln!("siderita: cannot start the open-in worker: {error}");
    }
}

/// What one selected entry is, as far as the «Abrir en» section asks: the
/// kind is decided by the folder model and by name, never by reading the file,
/// so the menu can ask it on the window's thread.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemKind {
    /// A folder, or a symlink to one.
    Folder,
    /// An image, a video or a sound, by name (`fluorita_core::MediaKind`).
    Media,
    /// A PDF, by name (`.pdf`, in any case): the one type Calcita's desktop
    /// entry declares, `application/pdf`, which the generic chooser below
    /// the section reaches through `xdg-mime` and this section by name.
    Pdf,
    /// Any other file.
    File,
}

/// One entry of the «Abrir en» section: a suite application reached through
/// [`open_in`], or the send-to-phone verb through Magnetita.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Grafita,
    Fluorita,
    Calcita,
    Hematita,
    Phone,
}

impl Target {
    /// The applications, in the order the menu shows them.
    pub const APPLICATIONS: [Self; 4] =
        [Self::Grafita, Self::Fluorita, Self::Calcita, Self::Hematita];

    /// The id the menu carries for this target.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Grafita => "grafita",
            Self::Fluorita => "fluorita",
            Self::Calcita => "calcita",
            Self::Hematita => "hematita",
            Self::Phone => "phone",
        }
    }

    /// The application target a menu id names; the phone has its own verb.
    #[must_use]
    pub fn application(key: &str) -> Option<Self> {
        Self::APPLICATIONS
            .into_iter()
            .find(|target| target.key() == key)
    }

    /// The activation name, which is also the desktop-file id's basename;
    /// `None` for the phone, which is not an application of its own.
    #[must_use]
    pub const fn activation_name(self) -> Option<ActivationName> {
        match self {
            Self::Grafita => Some(GRAFITA),
            Self::Fluorita => Some(FLUORITA),
            Self::Calcita => Some(CALCITA),
            Self::Hematita => Some(HEMATITA),
            Self::Phone => None,
        }
    }
}

/// The targets that apply to a selection, before asking what is installed:
/// Grafita takes any file (it decides by bytes and says so when one is not
/// text); Fluorita takes media, or one folder as a source; Calcita takes
/// PDFs; Hematita takes one folder, to see its usage; the phone takes any
/// file or files. A selection that mixes folders and files gets no
/// application, and an empty one none.
#[must_use]
pub fn suite_targets(selection: &[ItemKind]) -> Vec<Target> {
    if selection.is_empty() {
        return Vec::new();
    }
    let all_files = selection.iter().all(|kind| *kind != ItemKind::Folder);
    let all_media = selection.iter().all(|kind| *kind == ItemKind::Media);
    let all_pdf = selection.iter().all(|kind| *kind == ItemKind::Pdf);
    let one_folder = selection == [ItemKind::Folder];
    let mut targets = Vec::new();
    if all_files {
        targets.push(Target::Grafita);
    }
    if all_media || one_folder {
        targets.push(Target::Fluorita);
    }
    if all_pdf {
        targets.push(Target::Calcita);
    }
    if one_folder {
        targets.push(Target::Hematita);
    }
    if all_files {
        targets.push(Target::Phone);
    }
    targets
}

/// Which suite applications have a desktop entry, once [`probe_installed`]
/// has looked; `None` until then.
static INSTALLED: std::sync::OnceLock<Vec<Target>> = std::sync::OnceLock::new();

/// Looks up each suite application's desktop entry on a worker thread, once:
/// the walk reads the application directories, which the window's thread never
/// does. Until it answers, the menu offers no application.
pub fn probe_installed() {
    if INSTALLED.get().is_some() {
        return;
    }
    let worker = std::thread::Builder::new()
        .name("siderita-suite-probe".to_owned())
        .spawn(|| {
            let dirs = desktop_entry::application_search_dirs();
            let found = installed_in(&dirs);
            let _ = INSTALLED.set(found);
        });
    if let Err(error) = worker {
        eprintln!("siderita: cannot start the suite probe: {error}");
    }
}

/// The application targets whose desktop entry `dirs` hold, under the scan's
/// own shadowing rule (`desktop_entry::find`).
fn installed_in(dirs: &[PathBuf]) -> Vec<Target> {
    Target::APPLICATIONS
        .into_iter()
        .filter(|target| {
            target.activation_name().is_some_and(|name| {
                desktop_entry::find(dirs, &format!("{}.desktop", name.0)).is_some()
            })
        })
        .collect()
}

/// `targets` without the applications that are not installed; the phone
/// stays, its own condition is a connected device.
#[must_use]
pub fn only_installed(targets: Vec<Target>) -> Vec<Target> {
    let installed = INSTALLED.get().map_or(&[][..], Vec::as_slice);
    retain_installed(targets, installed)
}

/// The applications the probe found; empty until it answers.
#[must_use]
pub fn installed() -> &'static [Target] {
    INSTALLED.get().map_or(&[][..], Vec::as_slice)
}

/// `targets` without the applications missing from `installed`.
#[must_use]
pub fn retain_installed(mut targets: Vec<Target>, installed: &[Target]) -> Vec<Target> {
    targets.retain(|target| *target == Target::Phone || installed.contains(target));
    targets
}

/// Why an `open_in` did not open anything.
#[derive(Debug, PartialEq, Eq)]
pub enum OpenFailure {
    /// An instance owns the name and refused the paths (said on stderr).
    Unanswered,
    /// Nobody owned the name and the program could not be started; the
    /// spawn's own message, already worded for the person.
    Spawn(String),
}

/// What an `open_in` answer means: delivered; start the program when nobody
/// owns the name or the bus cannot settle it (no session bus, a timeout), so
/// the launch carries on standalone as `claim` does; or a failure when an
/// owner answered and refused.
fn settle(
    name: ActivationName,
    answer: Result<bool, ActivationError>,
    spawn: impl FnOnce() -> Result<(), String>,
) -> Result<(), OpenFailure> {
    match answer {
        Ok(true) => Ok(()),
        Ok(false) => spawn().map_err(OpenFailure::Spawn),
        Err(error @ ActivationError::Refused(_)) => {
            eprintln!("siderita: {} refused the paths: {error}", name.0);
            Err(OpenFailure::Unanswered)
        }
        Err(error) => {
            eprintln!("siderita: cannot reach {}, starting it: {error}", name.0);
            spawn().map_err(OpenFailure::Spawn)
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_default_hidden_from_menus_is_still_offered() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("siderita-default-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("hidden.desktop"),
            "[Desktop Entry]\nType=Application\nName=Hidden\nExec=true %f\nNoDisplay=true\n",
        )?;
        let mut apps = Vec::new();
        super::keep_default(std::slice::from_ref(&dir), &mut apps, "hidden.desktop");
        super::keep_default(std::slice::from_ref(&dir), &mut apps, "hidden.desktop");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "Hidden");
        Ok(())
    }

    #[test]
    fn an_appimage_is_typed_by_its_name() {
        use std::path::Path;
        for name in ["/x/app.AppImage", "/x/app.appimage", "/x/APP.APPIMAGE"] {
            assert_eq!(
                super::detect_mime(Path::new(name)).as_deref(),
                Some(super::APPIMAGE_MIME),
                "{name}"
            );
        }
        for name in ["/x/app.AppImage.txt", "/x/appimage", "/x/.appimage"] {
            assert!(!super::is_appimage(Path::new(name)), "{name}");
        }
    }

    use celestina_core::activation::ActivationError;
    use celestina_core::desktop_entry::{self, DesktopEntry};
    use std::cell::Cell;

    use super::{launch_for, launch_in, retain_installed, suite_targets, ItemKind, Target};
    use crate::copy;
    use std::path::{Path, PathBuf};

    type Test = Result<(), Box<dyn std::error::Error>>;

    /// Writes `entry` into a fresh application directory; the guard removes it.
    struct Apps(PathBuf);

    impl Apps {
        fn new(tag: &str, entry: &str, body: &str) -> Result<Self, std::io::Error> {
            let dir =
                std::env::temp_dir().join(format!("siderita-launch-{tag}-{}", std::process::id()));
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(entry), body)?;
            Ok(Self(dir))
        }

        fn dirs(&self) -> Vec<PathBuf> {
            vec![self.0.clone()]
        }
    }

    impl Drop for Apps {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_file_reaches_the_program_as_its_argument() -> Test {
        let apps = Apps::new("run", "fake.desktop", "")?;
        let out = apps.0.join("args");
        let script = apps.0.join("run.sh");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{0}.tmp' && mv '{0}.tmp' '{0}'\n",
                out.display()
            ),
        )?;
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        std::fs::write(
            apps.0.join("fake.desktop"),
            format!(
                "[Desktop Entry]\nType=Application\nName=Fake\nExec=\"{}\" --opt %f\n",
                script.display()
            ),
        )?;

        launch_in(&apps.dirs(), "fake.desktop", Path::new("/data/a b.txt"))?;

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let written = loop {
            if let Ok(text) = std::fs::read_to_string(&out) {
                break text;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the script never wrote"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(written, "--opt\n/data/a b.txt\n");
        Ok(())
    }

    #[test]
    fn an_id_without_the_suffix_finds_the_same_entry() -> Test {
        let apps = Apps::new(
            "suffix",
            "fakeapp-launch.desktop",
            "[Desktop Entry]\nType=Application\nName=Fake\nExec=fake %f\n",
        )?;
        for id in ["fakeapp-launch", "fakeapp-launch.desktop"] {
            let launch = launch_for(&apps.dirs(), id, Path::new("/a"))?;
            assert_eq!(launch.argv, ["fake", "/a"]);
        }
        Ok(())
    }

    #[test]
    fn an_unknown_id_is_named() -> Test {
        let apps = Apps::new("unknown", "other.desktop", "[Desktop Entry]\nExec=x\n")?;
        assert_eq!(
            launch_in(&apps.dirs(), "nope.desktop", Path::new("/a")),
            Err(copy::unknown_application("nope.desktop"))
        );
        Ok(())
    }

    #[test]
    fn an_exec_of_only_codes_is_refused_before_anything_starts() -> Test {
        let apps = Apps::new(
            "codes",
            "codes.desktop",
            "[Desktop Entry]\nType=Application\nName=Codes\nExec=%f\nDBusActivatable=true\n",
        )?;
        assert_eq!(
            launch_in(&apps.dirs(), "codes.desktop", Path::new("/a")),
            Err(copy::application_without_program("Codes"))
        );
        Ok(())
    }

    #[test]
    fn a_terminal_entry_is_built_with_the_terminal_words() -> Test {
        let apps = Apps::new(
            "term",
            "term.desktop",
            "[Desktop Entry]\nType=Application\nName=T\nExec=editor %f\nTerminal=true\n",
        )?;
        let launch = launch_for(&apps.dirs(), "term.desktop", Path::new("/a/b"))?;
        let argv: Vec<_> = launch
            .argv
            .iter()
            .map(|word| word.to_string_lossy())
            .collect();
        assert_eq!(argv, ["kitty", "-e", "editor", "/a/b"]);
        Ok(())
    }

    #[test]
    fn a_text_file_goes_to_grafita_and_the_phone() {
        assert_eq!(
            suite_targets(&[ItemKind::File]),
            vec![Target::Grafita, Target::Phone]
        );
    }

    #[test]
    fn an_image_goes_to_grafita_fluorita_and_the_phone() {
        assert_eq!(
            suite_targets(&[ItemKind::Media]),
            vec![Target::Grafita, Target::Fluorita, Target::Phone]
        );
    }

    #[test]
    fn a_pdf_goes_to_grafita_calcita_and_the_phone() {
        assert_eq!(
            suite_targets(&[ItemKind::Pdf]),
            vec![Target::Grafita, Target::Calcita, Target::Phone]
        );
        assert_eq!(
            suite_targets(&[ItemKind::Pdf, ItemKind::Pdf]),
            vec![Target::Grafita, Target::Calcita, Target::Phone]
        );
    }

    #[test]
    fn one_folder_goes_to_fluorita_and_hematita_only() {
        assert_eq!(
            suite_targets(&[ItemKind::Folder]),
            vec![Target::Fluorita, Target::Hematita]
        );
        assert_eq!(suite_targets(&[ItemKind::Folder, ItemKind::Folder]), vec![]);
    }

    #[test]
    fn a_mixed_selection_keeps_only_what_applies_to_every_entry() {
        assert_eq!(
            suite_targets(&[ItemKind::File, ItemKind::Media]),
            vec![Target::Grafita, Target::Phone]
        );
        assert_eq!(
            suite_targets(&[ItemKind::Media, ItemKind::Media]),
            vec![Target::Grafita, Target::Fluorita, Target::Phone]
        );
        assert_eq!(
            suite_targets(&[ItemKind::Pdf, ItemKind::File]),
            vec![Target::Grafita, Target::Phone]
        );
        assert_eq!(
            suite_targets(&[ItemKind::Pdf, ItemKind::Media]),
            vec![Target::Grafita, Target::Phone]
        );
        assert_eq!(suite_targets(&[ItemKind::File, ItemKind::Folder]), vec![]);
        assert_eq!(suite_targets(&[]), vec![]);
    }

    #[test]
    fn an_application_that_is_not_installed_is_hidden_but_the_phone_stays() {
        let all = suite_targets(&[ItemKind::Media]);
        assert_eq!(
            retain_installed(all.clone(), &[Target::Fluorita]),
            vec![Target::Fluorita, Target::Phone]
        );
        assert_eq!(retain_installed(all, &[]), vec![Target::Phone]);
    }

    #[test]
    fn only_a_desktop_entry_marks_an_application_installed(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("siderita-suite-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join(format!("{}.desktop", super::GRAFITA.0)),
            "[Desktop Entry]\nType=Application\nName=Grafita\nExec=grafita %F\n",
        )?;
        std::fs::write(
            dir.join(format!("{}.desktop", super::CALCITA.0)),
            "[Desktop Entry]\nType=Application\nName=Calcita\nExec=calcita %U\n",
        )?;
        let found = super::installed_in(std::slice::from_ref(&dir));
        std::fs::remove_dir_all(&dir)?;
        assert_eq!(found, vec![Target::Grafita, Target::Calcita]);
        Ok(())
    }

    #[test]
    fn a_qml_key_names_only_an_application() {
        assert_eq!(Target::application("hematita"), Some(Target::Hematita));
        assert_eq!(Target::application("calcita"), Some(Target::Calcita));
        assert_eq!(Target::application("phone"), None);
        assert_eq!(Target::application(""), None);
    }

    #[test]
    fn a_running_instance_takes_the_paths_and_nothing_is_spawned() {
        let spawned = Cell::new(false);
        let outcome = super::settle(super::GRAFITA, Ok(true), || {
            spawned.set(true);
            Ok(())
        });
        assert_eq!(outcome, Ok(()));
        assert!(!spawned.get());
    }

    #[test]
    fn the_program_is_spawned_only_when_nobody_owns_the_name() {
        let spawned = Cell::new(false);
        let outcome = super::settle(super::FLUORITA, Ok(false), || {
            spawned.set(true);
            Ok(())
        });
        assert_eq!(outcome, Ok(()));
        assert!(spawned.get());

        let spawned = Cell::new(false);
        let outcome = super::settle(
            super::HEMATITA,
            Err(ActivationError::Refused("no".to_owned())),
            || {
                spawned.set(true);
                Ok(())
            },
        );
        assert_eq!(outcome, Err(super::OpenFailure::Unanswered));
        assert!(!spawned.get(), "an owner that refused is not shadowed");
    }

    #[test]
    fn a_bus_that_cannot_settle_it_starts_the_program_standalone() {
        for answer in [
            Err(ActivationError::Bus("no session bus".to_owned())),
            Err(ActivationError::Timeout),
        ] {
            let spawned = Cell::new(false);
            let outcome = super::settle(super::GRAFITA, answer, || {
                spawned.set(true);
                Ok(())
            });
            assert_eq!(outcome, Ok(()));
            assert!(spawned.get());
        }
    }

    // The suite reads the file; this asks the question this module asks.
    fn parse(content: &str) -> Option<DesktopEntry> {
        desktop_entry::parse("test.desktop", content)
    }

    fn handles(entry: &DesktopEntry, mime: &str) -> bool {
        entry.is_listable() && entry.handles(mime)
    }

    const FIREFOX: &str = "\
[Desktop Entry]
Type=Application
Name=Firefox
Exec=firefox %u
MimeType=text/html;text/xml;x-scheme-handler/http;
";

    #[test]
    fn parses_name_type_and_mimetypes() -> Result<(), Box<dyn std::error::Error>> {
        let entry = parse(FIREFOX).ok_or("entry")?;
        assert_eq!(entry.name, "Firefox");
        assert!(entry.is_application);
        assert!(entry.mimetypes.iter().any(|mime| mime == "text/html"));
        Ok(())
    }

    #[test]
    fn handles_only_a_declared_mime() -> Result<(), Box<dyn std::error::Error>> {
        let entry = parse(FIREFOX).ok_or("entry")?;
        assert!(handles(&entry, "text/html"));
        assert!(!handles(&entry, "image/png"));
        Ok(())
    }

    #[test]
    fn a_hidden_or_nodisplay_entry_never_handles() -> Result<(), Box<dyn std::error::Error>> {
        let hidden = parse(
            "[Desktop Entry]\nType=Application\nName=X\nNoDisplay=true\nMimeType=text/html;\n",
        )
        .ok_or("entry")?;
        assert!(!handles(&hidden, "text/html"));
        Ok(())
    }

    #[test]
    fn only_the_desktop_entry_group_is_read() -> Result<(), Box<dyn std::error::Error>> {
        // A later action group with its own Name must not override the entry.
        let content = "\
[Desktop Entry]
Type=Application
Name=Real
MimeType=text/plain;

[Desktop Action new]
Name=Ventana nueva
";
        let entry = parse(content).ok_or("entry")?;
        assert_eq!(entry.name, "Real");
        Ok(())
    }

    /// RS-4: a FIFO named `x.desktop` in an application directory used to
    /// block the chooser — on the window's thread — for good. It is skipped, and the
    /// real entry beside it is still offered.
    #[test]
    fn a_fifo_named_like_an_entry_neither_blocks_nor_hides_the_others(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("siderita-apps-fifo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("firefox.desktop"), FIREFOX)?;
        let made = std::process::Command::new("mkfifo")
            .arg(dir.join("trampa.desktop"))
            .status()?;
        assert!(made.success());

        let apps = super::apps_in(
            std::slice::from_ref(&dir),
            "text/html",
            &celestina_core::CancellationToken::new(),
        )?;
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            apps,
            vec![super::DesktopApp {
                id: "firefox.desktop".to_owned(),
                name: "Firefox".to_owned(),
            }]
        );
        Ok(())
    }

    fn mime_root(tag: &str, file: &str, body: &str) -> Result<PathBuf, std::io::Error> {
        let root = std::env::temp_dir().join(format!("siderita-mime-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join(file);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, body)?;
        Ok(root)
    }

    #[test]
    fn mime_description_prefers_spanish() -> Test {
        let body = "<?xml version=\"1.0\"?>\n<mime-type xmlns=\"x\" type=\"text/plain\">\n  \
            <comment>plain text document</comment>\n  \
            <comment xml:lang=\"de\">Textdokument</comment>\n  \
            <comment xml:lang=\"es\">texto &amp; m\u{e1}s</comment>\n</mime-type>\n";
        let root = mime_root("es", "text/plain.xml", body)?;
        let found = super::mime_description_in(&root, "text/plain");
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(found.as_deref(), Some("texto & m\u{e1}s"));
        Ok(())
    }

    #[test]
    fn mime_description_falls_back_to_english_then_none() -> Test {
        let body = "<mime-type type=\"model/stl\"><comment xml:lang=\"de\">x</comment>\
            <comment>STL 3D model</comment></mime-type>";
        let root = mime_root("en", "model/stl.xml", body)?;
        let english = super::mime_description_in(&root, "model/stl");
        let missing = super::mime_description_in(&root, "text/plain");
        let hostile = super::mime_description_in(&root, "../../etc/passwd")
            .or_else(|| super::mime_description_in(&root, "../stl"));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(english.as_deref(), Some("STL 3D model"));
        assert_eq!(missing, None);
        assert_eq!(hostile, None);
        Ok(())
    }

    #[test]
    fn a_body_without_the_group_is_none() {
        assert!(parse("just some text\n").is_none());
    }
}
