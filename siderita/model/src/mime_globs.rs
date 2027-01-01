//! The file-name globs a MIME type stands for, from shared-mime-info
//! (`globs2`, `aliases`, `subclasses`): what the file chooser filters by when a
//! caller names types.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
};

/// The most bytes read of one of the database's files.
const FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct MimeGlobs {
    globs: BTreeMap<String, BTreeSet<String>>,
    aliases: BTreeMap<String, String>,
    /// `(subclass, parent)`.
    subclasses: Vec<(String, String)>,
}

impl MimeGlobs {
    /// The databases under the XDG data directories, the user's over the
    /// system's. Reads files: never on the window loop.
    #[must_use]
    pub fn system() -> MimeGlobs {
        let mut database = MimeGlobs::default();
        for applications in celestina_core::desktop_entry::application_search_dirs()
            .iter()
            .rev()
        {
            let Some(data) = applications.parent() else {
                continue;
            };
            let mime = data.join("mime");
            database.add(
                &read(&mime.join("globs2")),
                &read(&mime.join("aliases")),
                &read(&mime.join("subclasses")),
            );
        }
        database
    }

    /// Adds one database's files, over what is already there.
    pub fn add(&mut self, globs2: &str, aliases: &str, subclasses: &str) {
        for line in globs2.lines().filter(|line| !line.starts_with('#')) {
            let mut fields = line.split(':').skip(1);
            let (Some(mime), Some(glob)) = (fields.next(), fields.next()) else {
                continue;
            };
            if glob == "__NOGLOBS__" {
                self.globs.remove(mime);
            } else {
                self.globs
                    .entry(mime.to_owned())
                    .or_default()
                    .insert(glob.to_owned());
            }
        }
        let pairs = |text: &str| {
            text.lines()
                .filter_map(|line| line.split_once(' '))
                .map(|(a, b)| (a.to_owned(), b.to_owned()))
                .collect::<Vec<_>>()
        };
        self.aliases.extend(pairs(aliases));
        self.subclasses.extend(pairs(subclasses));
    }

    /// The globs of `mime` (`type/*` for a whole family), of its aliases and of
    /// every type that is a subclass of it. Never empty: a type with no globs,
    /// or an unreadable database, widens to `*` rather than hiding files.
    #[must_use]
    pub fn globs_for(&self, mime: &str) -> Vec<String> {
        let all = || vec!["*".to_owned()];
        let mime = mime.to_ascii_lowercase();
        if mime == "*/*" || mime == "application/octet-stream" {
            return all();
        }
        let canonical = |name: &str| {
            self.aliases
                .get(name)
                .map_or_else(|| name.to_owned(), Clone::clone)
        };
        let family = mime.strip_suffix('*').filter(|kind| kind.ends_with('/'));
        let mut wanted: BTreeSet<String> = match family {
            Some(kind) => self
                .globs
                .keys()
                .chain(self.aliases.keys())
                // A type may be named only as another's parent.
                .chain(self.subclasses.iter().flat_map(|(a, b)| [a, b]))
                .filter(|name| name.starts_with(kind))
                .map(|name| canonical(name))
                // `image/pdf` is an alias of a type outside the family.
                .filter(|name| name.starts_with(kind))
                .collect(),
            // Both: two types can be aliases of each other.
            None => BTreeSet::from([canonical(&mime), mime.clone()]),
        };
        loop {
            let before = wanted.len();
            // Every `text/` type is plain text, listed or not.
            if wanted.contains("text/plain") {
                let texts = self.globs.keys().filter(|name| name.starts_with("text/"));
                wanted.extend(texts.cloned());
            }
            for (child, parent) in &self.subclasses {
                if wanted.contains(&canonical(parent)) {
                    wanted.insert(child.clone());
                }
            }
            if wanted.len() == before {
                break;
            }
        }
        let globs: BTreeSet<&String> = wanted
            .iter()
            .filter_map(|name| self.globs.get(name))
            .flatten()
            .collect();
        if globs.is_empty() {
            return all();
        }
        globs.into_iter().cloned().collect()
    }
}

/// A database file's text; empty when it is missing or unreadable.
fn read(path: &Path) -> String {
    let mut bytes = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        if file.take(FILE_BYTES).read_to_end(&mut bytes).is_err() {
            bytes.clear();
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database() -> MimeGlobs {
        let mut database = MimeGlobs::default();
        database.add(
            "# comment\n50:video/mp4:*.mp4\n50:video/x-flv:*.flv\n50:text/plain:*.txt\n\
             50:text/x-python:*.py\n50:application/x-shellscript:*.sh\n50:application/zip:*.zip\n\
             50:application/java-archive:*.jar\n50:image/png:*.png\n",
            "application/x-zip application/zip\n",
            "application/x-shellscript text/plain\napplication/java-archive application/zip\n",
        );
        database
    }

    #[test]
    fn a_family_takes_every_type_in_it() {
        assert_eq!(database().globs_for("video/*"), ["*.flv", "*.mp4"]);
    }

    #[test]
    fn a_type_takes_its_subclasses_and_aliases() {
        let database = database();
        assert_eq!(database.globs_for("text/plain"), ["*.py", "*.sh", "*.txt"]);
        assert_eq!(database.globs_for("text/*"), ["*.py", "*.sh", "*.txt"]);
        assert_eq!(database.globs_for("application/x-zip"), ["*.jar", "*.zip"]);
        assert_eq!(database.globs_for("IMAGE/PNG"), ["*.png"]);
    }

    #[test]
    fn a_family_follows_its_own_types_and_the_parents_only_named() {
        let mut database = database();
        database.add(
            "50:video/x-matroska:*.mkv\n50:application/pdf:*.pdf\n",
            "image/pdf application/pdf\n",
            "video/x-matroska application/x-matroska\n",
        );
        assert_eq!(database.globs_for("image/*"), ["*.png"]);
        let applications = database.globs_for("application/*");
        assert!(applications.contains(&"*.mkv".to_owned()));
    }

    #[test]
    fn two_types_aliased_to_each_other_keep_both() {
        let mut database = MimeGlobs::default();
        database.add(
            "50:application/pkcs12:*.pem\n50:application/x-pkcs12:*.p12\n",
            "application/pkcs12 application/x-pkcs12\napplication/x-pkcs12 application/pkcs12\n",
            "",
        );
        assert_eq!(database.globs_for("application/pkcs12"), ["*.p12", "*.pem"]);
    }

    #[test]
    fn what_cannot_be_told_shows_everything() {
        let database = database();
        for mime in [
            "application/x-unheard-of",
            "*/*",
            "application/octet-stream",
        ] {
            assert_eq!(database.globs_for(mime), ["*"], "{mime}");
        }
        assert_eq!(MimeGlobs::default().globs_for("image/png"), ["*"]);
    }

    #[test]
    fn a_user_database_can_take_a_types_globs_away() {
        let mut database = database();
        database.add("50:image/png:__NOGLOBS__\n50:image/png:*.apng\n", "", "");
        assert_eq!(database.globs_for("image/png"), ["*.apng"]);
    }
}
