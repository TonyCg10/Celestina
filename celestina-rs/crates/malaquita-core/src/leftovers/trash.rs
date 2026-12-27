//! Sends the marked folders to the Trash, each one checked again just before.

use std::path::{Path, PathBuf};

use celestina_core::CancellationToken;

use super::Refusal;

/// What moving a list did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Where each folder was and its record in the Trash, which restores it.
    pub moved: Vec<(PathBuf, PathBuf)>,
    /// Folders that moved only in part: something in them stayed where it was.
    pub partial: Vec<PathBuf>,
    /// Folders that stay where they are, and why.
    pub failed: Vec<(PathBuf, String)>,
}

/// One entry in the Trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    /// Its record, which restores it.
    pub info: PathBuf,
    /// Something of it stayed where it was.
    pub partial: bool,
}

/// Moves one entry to the Trash; a link moves as a link. `token` cuts a copy to another
/// filesystem short.
///
/// # Errors
/// What the Trash answered.
pub fn to_trash(path: &Path, token: &CancellationToken) -> Result<Sent, String> {
    siderita_ops::trash(path, token, &mut |_| {})
        .map(|done| Sent {
            partial: !done.left_behind.is_empty(),
            info: done.info,
        })
        .map_err(|error| error.to_string())
}

/// Takes a moved entry back from its record.
///
/// # Errors
/// Why it could not be restored.
pub fn restore(info: &Path) -> Result<(), String> {
    siderita_ops::restore_from_trash(info, &CancellationToken::new())
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Moves `paths` one by one: `check` says whether each may still go, `send` moves it, and once
/// `cancelled` answers yes the rest stays. A folder that is already gone is not a failure.
pub fn move_all(
    paths: &[PathBuf],
    cancelled: &dyn Fn() -> bool,
    check: &mut dyn FnMut(&Path) -> Result<(), Refusal>,
    send: &mut dyn FnMut(&Path) -> Result<Sent, String>,
) -> Report {
    let mut report = Report::default();
    for path in paths {
        if cancelled() {
            report.failed.push((path.clone(), "cancelled".to_owned()));
            continue;
        }
        match check(path) {
            Ok(()) => match send(path) {
                Ok(sent) => {
                    if sent.partial {
                        report.partial.push(path.clone());
                    }
                    report.moved.push((path.clone(), sent.info));
                }
                Err(error) => report.failed.push((path.clone(), error)),
            },
            Err(Refusal::Gone) => {}
            Err(refusal) => report.failed.push((path.clone(), refusal.to_string())),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_path_is_never_sent() {
        let mut sent = Vec::new();
        let paths = [
            PathBuf::from("/a"),
            PathBuf::from("/b"),
            PathBuf::from("/c"),
        ];
        let report = move_all(
            &paths,
            &|| false,
            &mut |path| match path.to_str() {
                Some("/b") => Err(Refusal::Shared),
                Some("/c") => Err(Refusal::Gone),
                _ => Ok(()),
            },
            &mut |path| {
                sent.push(path.to_path_buf());
                Ok(Sent {
                    info: PathBuf::from("/info"),
                    partial: true,
                })
            },
        );
        assert_eq!(sent, vec![PathBuf::from("/a")]);
        assert_eq!(report.moved.len(), 1);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.partial, vec![PathBuf::from("/a")]);
    }

    #[test]
    fn a_cancelled_token_moves_nothing() {
        let path = std::env::temp_dir().join(format!("malaquita-cancel-{}", std::process::id()));
        std::fs::write(&path, "x").expect("written");
        let token = CancellationToken::new();
        token.cancel();
        assert!(to_trash(&path, &token).is_err());
        assert!(path.exists());
        std::fs::remove_file(&path).expect("removed");
    }

    #[test]
    fn a_cancel_between_folders_leaves_the_rest() {
        let sent = std::cell::Cell::new(0);
        let paths = [PathBuf::from("/a"), PathBuf::from("/b")];
        let report = move_all(&paths, &|| sent.get() > 0, &mut |_| Ok(()), &mut |_| {
            sent.set(sent.get() + 1);
            Ok(Sent {
                info: PathBuf::from("/info"),
                partial: false,
            })
        });
        assert_eq!(sent.get(), 1);
        assert_eq!(
            report.failed,
            vec![(paths[1].clone(), "cancelled".to_owned())]
        );
    }
}
