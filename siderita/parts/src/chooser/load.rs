//! What a chooser window reads off the loop: its rows from the launchers on
//! disk, their icon files, the type's description, the requester's name and
//! whether Malaquita is installed.

use std::path::PathBuf;

use super::{badge, display_line, Intro, Loaded, Row};
use celestina_core::desktop_entry::{self, DesktopEntry};
use celestina_fileart::icons;
use siderita_model::apps;

/// The launcher the store row looks for.
const STORE_ID: &str = "org.celestina.Malaquita.desktop";

/// What to read for one chooser call.
#[derive(Clone, Debug)]
pub struct Job {
    pub token: String,
    pub generation: u64,
    pub choices: Vec<String>,
    pub last_choice: Option<String>,
    pub content_type: String,
    pub app_id: String,
    /// The first read also gathers the [`Intro`].
    pub first: bool,
}

/// Reads `job`; blocks (files, `xdg-mime`): workers only.
pub fn read(job: &Job) -> Loaded {
    read_in(
        &desktop_entry::application_search_dirs(),
        job,
        apps::default_app_id,
    )
}

/// [`read`] over given directories and default lookup.
pub fn read_in(dirs: &[PathBuf], job: &Job, default_of: impl Fn(&str) -> Option<String>) -> Loaded {
    let default = (!job.content_type.is_empty())
        .then(|| default_of(&job.content_type))
        .flatten();
    let default = default
        .as_deref()
        .map(|id| id.strip_suffix(".desktop").unwrap_or(id));
    let mut rows = Vec::new();
    let mut icons = Vec::new();
    for id in &job.choices {
        let Some(entry) = listed(dirs, id) else {
            continue;
        };
        if let Some(file) = (!entry.icon.is_empty())
            .then(|| icons::resolve_icon(&entry.icon))
            .flatten()
        {
            icons.push((id.clone(), file));
        }
        rows.push(Row {
            id: id.clone(),
            name: display_line(&entry.name),
            badge: badge(id, default, job.last_choice.as_deref()),
        });
    }
    let intro = job.first.then(|| Intro {
        description: apps::mime_description(&job.content_type),
        requester: (!job.app_id.is_empty())
            .then(|| listed_any(dirs, &job.app_id))
            .flatten()
            .map(|entry| display_line(&entry.name))
            .filter(|name| !name.is_empty()),
        store: desktop_entry::find(dirs, STORE_ID).is_some(),
    });
    Loaded {
        token: job.token.clone(),
        generation: job.generation,
        rows,
        icons,
        intro,
    }
}

/// The launcher `<id>.desktop` when it exists and is meant to be listed.
fn listed(dirs: &[PathBuf], id: &str) -> Option<DesktopEntry> {
    listed_any(dirs, id).filter(DesktopEntry::is_listable)
}

fn listed_any(dirs: &[PathBuf], id: &str) -> Option<DesktopEntry> {
    desktop_entry::find(dirs, &format!("{id}.desktop"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(dir: &std::path::Path, id: &str, body: &str) {
        let text = format!("[Desktop Entry]\nType=Application\nExec=x\n{body}\n");
        assert!(std::fs::write(dir.join(format!("{id}.desktop")), text).is_ok());
    }

    #[test]
    fn rows_come_from_listed_launchers_with_their_badges() {
        let dir = std::env::temp_dir().join(format!("siderita-load-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        entry(&dir, "zed", "Name=Zed");
        entry(&dir, "vim", "Name=Vim");
        entry(&dir, "hidden", "Name=Hidden\nNoDisplay=true");
        entry(&dir, "one.ablaze.floorp", "Name=Floorp");
        let job = Job {
            token: "c1".to_owned(),
            generation: 3,
            choices: ["zed", "vim", "hidden", "gone"].map(str::to_owned).to_vec(),
            last_choice: Some("zed".to_owned()),
            content_type: "text/plain".to_owned(),
            app_id: "one.ablaze.floorp".to_owned(),
            first: true,
        };
        let loaded = read_in(std::slice::from_ref(&dir), &job, |_| {
            Some("vim.desktop".to_owned())
        });
        let _ = std::fs::remove_dir_all(&dir);
        let rows: Vec<_> = loaded
            .rows
            .iter()
            .map(|r| (r.id.as_str(), r.name.as_str(), r.badge))
            .collect();
        use crate::chooser::Badge;
        assert_eq!(
            rows,
            vec![
                ("zed", "Zed", Some(Badge::Last)),
                ("vim", "Vim", Some(Badge::Default))
            ]
        );
        assert_eq!(loaded.generation, 3);
        let intro = loaded.intro.unwrap_or_default();
        assert_eq!(intro.requester.as_deref(), Some("Floorp"));
        assert!(!intro.store, "no Malaquita in this directory");
    }
}
