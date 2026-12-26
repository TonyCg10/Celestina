//! Install check of the packaged helper: root-owned regular file, no group or
//! other write on it or on any directory above it.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// What the check found at the helper path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelperState {
    Missing,
    /// Present but not trustworthy; the reason is a short English phrase.
    Unsafe(String),
    Ready,
}

const GROUP_OTHER_WRITE: u32 = 0o022;

/// Checks the helper at `path` as root would trust it.
#[must_use]
pub fn check(path: &Path) -> HelperState {
    check_owned_by(path, 0, Path::new("/"))
}

/// `top` is the highest directory examined; production passes `/`, tests pass
/// their temp directory so the world-writable `/tmp` above it is out of scope.
fn check_owned_by(path: &Path, uid: u32, top: &Path) -> HelperState {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return HelperState::Missing,
        Err(err) => return HelperState::Unsafe(format!("cannot stat the helper: {err}")),
    };
    if !meta.file_type().is_file() {
        return HelperState::Unsafe("not a regular file".to_owned());
    }
    if meta.uid() != uid {
        return HelperState::Unsafe("not owned by root".to_owned());
    }
    if meta.mode() & GROUP_OTHER_WRITE != 0 {
        return HelperState::Unsafe("writable by group or others".to_owned());
    }
    let mut dir = path.parent();
    while let Some(current) = dir {
        let dir_meta = match fs::symlink_metadata(current) {
            Ok(meta) => meta,
            Err(err) => {
                return HelperState::Unsafe(format!("cannot stat {}: {err}", current.display()))
            }
        };
        if dir_meta.mode() & GROUP_OTHER_WRITE != 0 {
            return HelperState::Unsafe(format!(
                "{} is writable by group or others",
                current.display()
            ));
        }
        if dir_meta.uid() != uid {
            return HelperState::Unsafe(format!("{} is not owned by root", current.display()));
        }
        dir = if current == top {
            None
        } else {
            current.parent()
        };
    }
    HelperState::Ready
}

#[cfg(test)]
mod tests {
    use super::*;
    use malaquita_proto::request::ACTIONS;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("malaquita-install-{}-{n}", std::process::id()));
            fs::create_dir_all(&dir).expect("temp dir");
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).expect("dir mode");
            Self(dir)
        }
        fn file(&self, mode: u32) -> PathBuf {
            let path = self.0.join("helper");
            fs::write(&path, b"x").expect("write");
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("file mode");
            path
        }
        fn owner(&self) -> u32 {
            fs::metadata(&self.0).expect("meta").uid()
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn check_missing() {
        let tmp = Tmp::new();
        assert_eq!(check(&tmp.0.join("nope")), HelperState::Missing);
    }

    #[test]
    fn check_symlink_is_unsafe() {
        let tmp = Tmp::new();
        let target = tmp.file(0o755);
        let link = tmp.0.join("link");
        symlink(&target, &link).expect("symlink");
        assert!(
            matches!(check_owned_by(&link, tmp.owner(), &tmp.0), HelperState::Unsafe(r) if r.contains("regular"))
        );
    }

    #[test]
    fn check_group_writable_is_unsafe() {
        let tmp = Tmp::new();
        let path = tmp.file(0o775);
        assert!(
            matches!(check_owned_by(&path, tmp.owner(), &tmp.0), HelperState::Unsafe(r) if r.contains("group"))
        );
    }

    #[test]
    fn check_writable_parent_is_unsafe() {
        let tmp = Tmp::new();
        let path = tmp.file(0o755);
        fs::set_permissions(&tmp.0, fs::Permissions::from_mode(0o777)).expect("dir mode");
        let state = check_owned_by(&path, tmp.owner(), &tmp.0);
        assert!(matches!(state, HelperState::Unsafe(r) if r.contains("writable")));
    }

    #[test]
    fn check_ready_for_matching_owner() {
        let tmp = Tmp::new();
        let path = tmp.file(0o755);
        assert_eq!(
            check_owned_by(&path, tmp.owner(), &tmp.0),
            HelperState::Ready
        );
    }

    #[test]
    fn check_wrong_owner_is_unsafe() {
        let tmp = Tmp::new();
        let path = tmp.file(0o755);
        let other = tmp.owner().wrapping_add(1);
        assert!(
            matches!(check_owned_by(&path, other, &tmp.0), HelperState::Unsafe(r) if r.contains("root"))
        );
    }

    #[test]
    fn policy_xml_parses_and_lists_the_seven_actions_with_argv1() {
        use quick_xml::events::Event;
        use quick_xml::Reader;
        let xml =
            include_str!("../../../../malaquita-helper/packaging/org.celestina.malaquita.policy");
        let mut reader = Reader::from_str(xml);
        let mut found: Vec<(String, String, String)> = Vec::new();
        let mut action = String::new();
        let mut key = String::new();
        let mut path = String::new();
        let mut argv1 = String::new();
        let mut keep = false;
        let mut in_defaults = false;
        loop {
            match reader.read_event().expect("well-formed xml") {
                Event::Start(e) => match e.name().as_ref() {
                    b"action" => {
                        action = attr(&e, "id");
                        path.clear();
                        argv1.clear();
                    }
                    b"annotate" => key = attr(&e, "key"),
                    b"defaults" => in_defaults = true,
                    _ => {}
                },
                Event::Text(t) => {
                    let text = t.decode().expect("utf-8").into_owned();
                    if key == "org.freedesktop.policykit.exec.path" {
                        path = text;
                    } else if key == "org.freedesktop.policykit.exec.argv1" {
                        argv1 = text;
                    } else if in_defaults && text.contains("_keep") {
                        keep = true;
                    }
                }
                Event::End(e) => match e.name().as_ref() {
                    b"annotate" => key.clear(),
                    b"defaults" => in_defaults = false,
                    b"action" => found.push((action.clone(), argv1.clone(), path.clone())),
                    _ => {}
                },
                Event::Eof => break,
                _ => {}
            }
        }
        assert!(!keep, "no _keep defaults");
        assert_eq!(found.len(), ACTIONS.len());
        for (word, id) in ACTIONS {
            let hit = found
                .iter()
                .find(|(a, _, _)| a == id)
                .unwrap_or_else(|| panic!("missing {id}"));
            assert_eq!(hit.1, word, "{id}");
            assert_eq!(hit.2, malaquita_proto::HELPER_PATH, "{id}");
        }
    }

    fn attr(e: &quick_xml::events::BytesStart<'_>, name: &str) -> String {
        e.try_get_attribute(name)
            .ok()
            .flatten()
            .map(|a| String::from_utf8_lossy(&a.value).into_owned())
            .unwrap_or_default()
    }
}
