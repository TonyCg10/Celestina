//! `AppImage` programs as the window shows them: what the sheet offers, the permissions it
//! sends and the updates «Actualizar todo» asks for. Calisto
//! does the work; nothing here reads a file.

use calisto_client::appimages::{AppimageItem, Grants, Inspected, VersionRelation};
use calisto_client::Action;

/// What the sheet offers to do with the inspected file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetAction {
    Install,
    Update,
    /// An older version than the installed one: offered, with a warning.
    Downgrade,
    AlreadyInstalled,
    /// Calisto refuses to install a program that needs X11, although it inspects it.
    NeedsX11,
}

/// The sheet's action, from how the file relates to the installed program of its name.
#[must_use]
pub fn sheet_action(inspected: &Inspected) -> SheetAction {
    if inspected.x11.is_some() {
        return SheetAction::NeedsX11;
    }
    match inspected.exists.as_ref().map(|e| &e.relation) {
        None => SheetAction::Install,
        Some(VersionRelation::Older) => SheetAction::Downgrade,
        Some(VersionRelation::Same) => SheetAction::AlreadyInstalled,
        // A newer word of a newer Calisto reads as newer: Calisto still decides.
        Some(_) => SheetAction::Update,
    }
}

/// The permissions the person checked on one sheet; all off until they check one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Choices {
    pub network: bool,
    pub dri: bool,
    pub pulseaudio: bool,
}

impl From<Choices> for Grants {
    fn from(choices: Choices) -> Self {
        Grants {
            network: choices.network,
            dri: choices.dri,
            pulseaudio: choices.pulseaudio,
        }
    }
}

/// The install of the file at `path` as it was inspected (its digest travels, so a file changed
/// since is refused). `None` when there is nothing Calisto would install.
#[must_use]
pub fn install_action(path: &str, inspected: &Inspected, choices: Choices) -> Option<Action> {
    (!matches!(
        sheet_action(inspected),
        SheetAction::AlreadyInstalled | SheetAction::NeedsX11
    ))
    .then(|| Action::AppimageInstall {
        path: path.to_owned(),
        sha256: inspected.sha256.clone(),
        replace: inspected.exists.is_some(),
        grants: choices.into(),
    })
}

/// Whether the item is an installed program. The area also lists a first install while it runs
/// or after it failed, which only has a reason to show and dismiss.
#[must_use]
pub fn is_installed(item: &AppimageItem) -> bool {
    item.installed_at.is_some()
}

/// One update for every program that has one and is neither waiting for a review nor busy.
#[must_use]
pub fn update_actions(items: &[AppimageItem]) -> Vec<Action> {
    items
        .iter()
        .filter(|a| a.update.available.is_some() && a.review.is_none() && a.job.is_none())
        .map(|a| Action::AppimageUpdate {
            name: a.key.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use calisto_client::appimages::{AppimageJob, AppimageJobKind, InspectInstalled, JobPhase};
    use calisto_client::{FakeSource, Source};

    fn inspected(relation: Option<VersionRelation>) -> Inspected {
        let source = FakeSource::preview();
        let mut info: Inspected = serde_json::from_value(serde_json::json!({
            "name": "krita", "display": "Krita", "sha256": "a".repeat(64), "version": "2",
            "file_bytes": 1, "tree_bytes_estimate": 2,
            "signature": {"state": "unsigned", "fingerprint": null, "uid": null, "pin": "none"},
            "update": {"kind": "none", "line": null, "where": null},
            "electron": false, "x11": null, "proposals": [], "exists": null
        }))
        .expect("inspected");
        info.exists = relation.map(|relation| InspectInstalled {
            version: source.appimages().first().and_then(|a| a.version.clone()),
            relation,
        });
        info
    }

    fn item(name: &str) -> AppimageItem {
        FakeSource::preview()
            .appimages()
            .into_iter()
            .find(|a| a.key == name)
            .expect("in the preview")
    }

    #[test]
    fn each_relation_has_its_action() {
        for (relation, expected) in [
            (None, SheetAction::Install),
            (Some(VersionRelation::Newer), SheetAction::Update),
            (Some(VersionRelation::Older), SheetAction::Downgrade),
            (Some(VersionRelation::Same), SheetAction::AlreadyInstalled),
        ] {
            assert_eq!(sheet_action(&inspected(relation)), expected);
        }
    }

    #[test]
    fn an_untouched_sheet_grants_nothing_and_replaces_only_what_exists() {
        let action = install_action("/a", &inspected(None), Choices::default());
        assert_eq!(
            action,
            Some(Action::AppimageInstall {
                path: "/a".to_owned(),
                sha256: "a".repeat(64),
                replace: false,
                grants: Grants {
                    network: false,
                    dri: false,
                    pulseaudio: false
                },
            })
        );
        let choices = Choices {
            network: true,
            ..Choices::default()
        };
        let newer = install_action("/a", &inspected(Some(VersionRelation::Newer)), choices);
        assert!(matches!(
            newer,
            Some(Action::AppimageInstall { replace: true, grants, .. })
                if grants.network && !grants.dri && !grants.pulseaudio
        ));
        assert_eq!(
            install_action("/a", &inspected(Some(VersionRelation::Same)), choices),
            None
        );
    }

    #[test]
    fn updates_skip_reviews_and_running_jobs() {
        let mut ready = item("krita");
        ready.review = None;
        ready.job = None;
        ready.update.available = Some("9".to_owned());
        let mut reviewed = ready.clone();
        reviewed.key = "kdenlive".to_owned();
        reviewed.review = item("kdenlive").review;
        let mut busy = ready.clone();
        busy.key = "busy".to_owned();
        busy.job = Some(AppimageJob {
            kind: AppimageJobKind::Update,
            phase: JobPhase::Scan,
            done: 0,
            total: None,
        });
        let mut current = ready.clone();
        current.key = "current".to_owned();
        current.update.available = None;
        assert_eq!(
            update_actions(&[ready, reviewed, busy, current]),
            [Action::AppimageUpdate {
                name: "krita".to_owned()
            }]
        );
    }
}
