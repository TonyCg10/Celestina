//! The «Abrir en» section of an entry's menu: which of the suite's
//! applications apply to the acting entries, opening them there, and sending
//! files to a phone.
//!
//! The kind of each entry is decided by the folder model and by name, never
//! by reading the file, so the menu can ask it on the window's thread.

use std::path::{Path, PathBuf};

use crate::apps::{self, ItemKind, Target};
use crate::shell::spawn_detached_all;

/// Each entry's kind: a folder when the folder model says so (a symlink to a
/// folder counts: activating it navigates), media or a PDF by name, any other
/// file (a broken symlink among them) otherwise.
pub fn item_kinds(paths: &[PathBuf], folders: &[bool]) -> Vec<ItemKind> {
    paths
        .iter()
        .zip(folders)
        .map(|(path, folder)| {
            if *folder {
                ItemKind::Folder
            } else if fluorita_core::MediaKind::classify_path(path).is_some() {
                ItemKind::Media
            } else if is_pdf_name(path) {
                ItemKind::Pdf
            } else {
                ItemKind::File
            }
        })
        .collect()
}

/// Whether `path` is named as a PDF: the extension `pdf` in any case, as
/// Calcita itself admits a path.
fn is_pdf_name(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
}

/// The targets that apply to the entries `paths` name (`folders` parallel to
/// them), among the applications in `installed`; the phone stays when every
/// entry is a file (its own condition, a connected device, is the menu's).
pub fn targets(paths: &[PathBuf], folders: &[bool], installed: &[Target]) -> Vec<Target> {
    if folders.len() != paths.len() {
        return Vec::new();
    }
    apps::retain_installed(apps::suite_targets(&item_kinds(paths, folders)), installed)
}

/// Opens `paths` in `target`, on a worker: through the running instance, else
/// by starting the program on them. `failed` hears a failed start, worded for
/// the person; a refusal by a running instance is already on stderr.
pub fn open(target: Target, paths: Vec<PathBuf>, failed: impl FnOnce(String) + Send + 'static) {
    let Some(name) = target.activation_name() else {
        return;
    };
    if paths.is_empty() {
        return;
    }
    apps::open_in(
        name,
        paths,
        move |paths| match target {
            // Hematita's program is reached by its desktop id, as
            // `gtk-launch` finds it; it looks at one folder.
            Target::Hematita => paths
                .first()
                .map_or(Ok(()), |path| apps::launch_with(name.0, path)),
            Target::Grafita => spawn_detached_all("grafita", paths),
            Target::Fluorita => spawn_detached_all("fluorita", paths),
            Target::Calcita => spawn_detached_all("calcita", paths),
            // Not an application: `activation_name` is `None` for it.
            Target::Phone => Ok(()),
        },
        move |outcome| {
            if let Err(apps::OpenFailure::Spawn(message)) = outcome {
                failed(message);
            }
        },
    );
}

/// Sends each file to the phone `device`, one call of `send` per path: the
/// path leaves as its bytes, never as display text.
pub fn send(send: impl Fn(&str, PathBuf), device: &str, paths: Vec<PathBuf>) {
    if device.is_empty() {
        return;
    }
    for path in paths {
        send(device, path);
    }
}

#[cfg(test)]
mod tests {
    use super::{item_kinds, send, targets, ItemKind, Target};
    use std::cell::RefCell;
    use std::path::PathBuf;

    #[test]
    fn a_symlink_to_a_folder_is_a_folder_and_a_broken_one_a_file() {
        let dir = std::env::temp_dir().join(format!("siderita-suite-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(dir.join("real")).is_ok());
        let to_folder = dir.join("to-folder");
        let broken = dir.join("broken");
        assert!(std::os::unix::fs::symlink(dir.join("real"), &to_folder).is_ok());
        assert!(std::os::unix::fs::symlink(dir.join("nowhere"), &broken).is_ok());
        let paths: Vec<PathBuf> = vec![to_folder, broken];
        let folders: Vec<bool> = paths.iter().map(|path| path.is_dir()).collect();
        let kinds = item_kinds(&paths, &folders);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(kinds, vec![ItemKind::Folder, ItemKind::File]);
    }

    #[test]
    fn media_and_pdfs_are_decided_by_name() {
        let paths = vec![
            PathBuf::from("/x/photo.png"),
            PathBuf::from("/x/notes"),
            PathBuf::from("/x/informe.pdf"),
            PathBuf::from("/x/INFORME.PDF"),
            PathBuf::from("/x/pdf"),
        ];
        assert_eq!(
            item_kinds(&paths, &[false; 5]),
            vec![
                ItemKind::Media,
                ItemKind::File,
                ItemKind::Pdf,
                ItemKind::Pdf,
                ItemKind::File
            ]
        );
    }

    #[test]
    fn targets_keep_the_installed_applications_and_the_phone() {
        let paths = vec![PathBuf::from("/x/photo.png")];
        let all = Target::APPLICATIONS;
        assert_eq!(
            targets(&paths, &[false], &all),
            vec![Target::Grafita, Target::Fluorita, Target::Phone]
        );
        assert_eq!(
            targets(&paths, &[false], &[Target::Fluorita]),
            vec![Target::Fluorita, Target::Phone]
        );
        assert!(targets(&paths, &[], &all).is_empty());
    }

    #[test]
    fn a_send_makes_one_call_per_file_and_none_without_a_device() {
        let calls = RefCell::new(Vec::new());
        let paths = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        send(
            |d, p| calls.borrow_mut().push((d.to_owned(), p)),
            "ph",
            paths.clone(),
        );
        send(|d, p| calls.borrow_mut().push((d.to_owned(), p)), "", paths);
        assert_eq!(calls.borrow().len(), 2);
    }
}
