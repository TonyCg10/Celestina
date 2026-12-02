//! The open windows answered by the default search.

use celestina_core::desktop_entry::DesktopEntry;
use celestina_shell::launcher::{score, Match};

use super::bounded;
use crate::{
    bubbles::{Bubbles, Link},
    providers::niri::NiriModel,
};

/// The most windows the default search lists; its caller cuts to it.
pub const MAX_WINDOWS: usize = 4;

/// Where a window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// On the workspace with this index on its output, from 1.
    Workspace(u8),
    /// Minimised: Melibea keeps it.
    Minimised,
}

/// A window that answers a query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowHit {
    pub id: u64,
    /// The first line of the title, bounded.
    pub title: String,
    /// The application id, bounded.
    pub app_id: String,
    pub icon: Option<String>,
    pub place: Place,
    pub quality: Match,
}

fn hit(
    id: u64,
    title: Option<&str>,
    app_id: Option<&str>,
    icon: Option<&str>,
    place: Place,
    query: &str,
) -> Option<WindowHit> {
    // The selector's shape: the title is the name, the application id one
    // of the texts that answer only loosely.
    let probe = DesktopEntry {
        name: bounded(title.unwrap_or("")),
        generic_name: bounded(app_id.unwrap_or("")),
        ..DesktopEntry::default()
    };
    let quality = score(&probe, query)?;
    Some(WindowHit {
        id,
        title: probe.name,
        app_id: probe.generic_name,
        icon: icon.filter(|name| !name.is_empty()).map(str::to_owned),
        place,
        quality,
    })
}

/// Every window `query` matches, best first (the caller filters them and
/// keeps [`MAX_WINDOWS`]); the
/// model's windows in its order, then Melibea's, within a tier. None for a
/// blank query. A minimised window (in `bubbles` while the link is live) is
/// listed once, as [`Place::Minimised`], even when the model still holds it.
/// A model window whose workspace is unknown is not listed.
#[must_use]
pub fn hits(model: Option<&NiriModel>, bubbles: &Bubbles, query: &str) -> Vec<WindowHit> {
    let query = bounded(query.trim());
    if query.is_empty() {
        return Vec::new();
    }
    let minimised: &[_] = if bubbles.link == Link::Live {
        &bubbles.windows
    } else {
        &[]
    };
    let mut found: Vec<WindowHit> = Vec::new();
    if let Some(model) = model {
        for window in &model.windows {
            if minimised.iter().any(|bubble| bubble.id == window.id) {
                continue;
            }
            let Some(idx) = window
                .workspace_id
                .and_then(|id| model.workspaces.iter().find(|space| space.id == id))
                .map(|space| space.idx)
            else {
                continue;
            };
            found.extend(hit(
                window.id,
                window.title.as_deref(),
                window.app_id.as_deref(),
                window.icon.as_deref(),
                Place::Workspace(idx),
                &query,
            ));
        }
    }
    for bubble in minimised {
        found.extend(hit(
            bubble.id,
            bubble.title.as_deref(),
            bubble.app_id.as_deref(),
            bubble.icon_name.as_deref(),
            Place::Minimised,
            &query,
        ));
    }
    // Stable: equal tiers keep the order they were found in.
    found.sort_by_key(|hit| std::cmp::Reverse(hit.quality));
    found
}

#[cfg(test)]
mod tests {
    use celestina_shell::melibea::Window as Bubble;

    use super::*;
    use crate::bubbles::Link;
    use crate::providers::niri::{Window, Workspace};

    fn workspace(id: u64, idx: u8) -> Workspace {
        Workspace {
            id,
            idx,
            name: None,
            output: None,
            is_active: false,
            is_focused: false,
            columns: 0,
        }
    }

    fn window(id: u64, workspace_id: u64, title: &str, app_id: &str) -> Window {
        Window {
            id,
            title: Some(title.to_owned()),
            app_id: Some(app_id.to_owned()),
            workspace_id: Some(workspace_id),
            icon: Some("icon".to_owned()),
            ..Window::default()
        }
    }

    fn model(windows: Vec<Window>) -> NiriModel {
        NiriModel {
            workspaces: vec![workspace(10, 1), workspace(20, 2)],
            windows,
            ..NiriModel::default()
        }
    }

    fn bubble(id: u64, title: &str) -> Bubble {
        Bubble {
            id,
            app_id: Some("app".to_owned()),
            title: Some(title.to_owned()),
            icon_name: Some("bubble-icon".to_owned()),
        }
    }

    fn live(windows: Vec<Bubble>) -> Bubbles {
        Bubbles {
            windows,
            link: Link::Live,
        }
    }

    fn ids(hits: &[WindowHit]) -> Vec<u64> {
        hits.iter().map(|hit| hit.id).collect()
    }

    #[test]
    fn a_window_answers_by_title_then_by_application_id() {
        let m = model(vec![
            window(1, 10, "Notes", "org.example.Term"),
            window(2, 20, "Terminal", "kitty"),
            window(3, 10, "Readme", "other"),
        ]);
        let got = hits(Some(&m), &Bubbles::default(), "TERM");
        assert_eq!(ids(&got), [2, 1]);
        assert_eq!(got[0].place, Place::Workspace(2));
        assert_eq!(got[1].place, Place::Workspace(1));
        assert_eq!(got[0].quality, Match::Prefix);
        assert_eq!(got[1].quality, Match::Loose);
        assert_eq!(got[0].icon.as_deref(), Some("icon"));
        assert_eq!(got[0].app_id, "kitty");
    }

    #[test]
    fn a_tier_keeps_the_models_order_and_every_window_answers() {
        let many: Vec<_> = (0..9)
            .map(|i| window(50 - i, 10, &format!("Doc {i}"), "app"))
            .collect();
        let got = hits(Some(&model(many)), &Bubbles::default(), "doc");
        // The caller cuts to `MAX_WINDOWS` after its own filter.
        assert_eq!(ids(&got), [50, 49, 48, 47, 46, 45, 44, 43, 42]);
        assert!(got.len() > MAX_WINDOWS);
    }

    #[test]
    fn a_blank_query_and_a_missing_model_answer_nothing() {
        let m = model(vec![window(1, 10, "a", "b")]);
        assert!(hits(Some(&m), &Bubbles::default(), "").is_empty());
        assert!(hits(Some(&m), &Bubbles::default(), "  ").is_empty());
        assert!(hits(None, &Bubbles::default(), "a").is_empty());
    }

    #[test]
    fn a_minimised_window_is_listed_once_as_minimised() {
        let m = model(vec![
            window(1, 10, "Alpha", "a"),
            window(2, 10, "Alps", "a"),
        ]);
        let b = live(vec![bubble(2, "Alps"), bubble(7, "Alpine")]);
        let got = hits(Some(&m), &b, "alp");
        let places: Vec<_> = got.iter().map(|hit| (hit.id, hit.place)).collect();
        assert_eq!(
            places,
            [
                (1, Place::Workspace(1)),
                (2, Place::Minimised),
                (7, Place::Minimised)
            ]
        );
        assert_eq!(got[2].icon.as_deref(), Some("bubble-icon"));
        // Without a model the minimised ones still answer.
        assert_eq!(ids(&hits(None, &b, "alpine")), [7]);
    }

    #[test]
    fn a_link_that_is_not_live_adds_nothing() {
        for link in [Link::Absent, Link::Refused, Link::Unavailable] {
            let b = Bubbles {
                windows: vec![bubble(7, "Alpine")],
                link,
            };
            assert!(hits(None, &b, "alp").is_empty(), "{link:?}");
            // The model's own window stays a workspace window.
            let m = model(vec![window(7, 10, "Alpine", "a")]);
            assert_eq!(hits(Some(&m), &b, "alp")[0].place, Place::Workspace(1));
        }
    }

    #[test]
    fn a_hostile_title_gives_one_bounded_hit() {
        let title = format!("Doc\n{}", "\u{1f600}\u{5d0}".repeat(5_000));
        let m = model(vec![window(1, 10, &title, &"x".repeat(10_000))]);
        let got = hits(Some(&m), &Bubbles::default(), "doc");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].title, "Doc");
        assert!(got[0].app_id.chars().count() <= crate::launcher::search::MAX_TEXT);
        let long = format!("{}\u{1f600}", "w".repeat(10_000));
        let m = model(vec![window(2, 10, &long, "")]);
        let got = hits(Some(&m), &Bubbles::default(), "w");
        assert_eq!(
            got[0].title.chars().count(),
            crate::launcher::search::MAX_TEXT
        );
        assert!(hits(Some(&m), &Bubbles::default(), &"w".repeat(10_000)).len() <= 1);
    }

    #[test]
    fn a_window_without_a_known_workspace_is_not_listed() {
        let mut orphan = window(1, 99, "Alpha", "a");
        let m = model(vec![orphan.clone()]);
        assert!(hits(Some(&m), &Bubbles::default(), "alp").is_empty());
        orphan.workspace_id = None;
        let m = model(vec![orphan]);
        assert!(hits(Some(&m), &Bubbles::default(), "alp").is_empty());
    }
}
