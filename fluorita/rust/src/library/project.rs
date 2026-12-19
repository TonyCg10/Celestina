// language-contract: allow-non-english (tests cite the window copy; workers match localised XDG folder names)
//! Turning the catalogue into what the window shows: the rows of the gallery
//! and of the music list, the side list's folders with their counts and the
//! header's sentence. Pure; when to project belongs to `library`.

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};

use fluorita_core::{
    gallery, Catalogue, GalleryFilter, GalleryOrder, MediaKind, MusicLibrary, Query, SourceId,
    SourceScope, SourceSet,
};

use crate::copy;

/// Where the library stands: `Stored` while the last known library is on
/// screen and a walk runs, `Ready` once the walk was folded in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Empty,
    Scanning,
    Stored,
    Ready,
    Error,
}

/// One cell of the gallery. The path is the file's own bytes; the name is the
/// lossy text a person reads, and the two are never swapped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GalleryRow {
    pub path: PathBuf,
    pub name: String,
    pub kind: MediaKind,
    /// `false` once a scan or the watch found the file gone: the cell stays,
    /// dimmed (a disconnected drive is not data loss).
    pub available: bool,
    pub duration: Option<Duration>,
}

/// One track of the music list, already in projection order (artist, album,
/// track).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MusicRow {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub number: Option<u32>,
    pub duration: Option<Duration>,
    pub available: bool,
}

/// A configured root, with how many items the catalogue holds under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRow {
    pub id: SourceId,
    pub name: String,
    /// The root as display text, for a tooltip; never reopened from this.
    pub location: String,
    pub items: usize,
}

/// Everything one publication produces. Built on a worker, never on the loop
/// thread.
#[derive(Default)]
pub struct LibrarySnapshot {
    pub state: Phase,
    pub summary: String,
    pub truncated: bool,
    pub image_count: usize,
    pub video_count: usize,
    pub track_count: usize,
    pub gallery: Vec<GalleryRow>,
    pub music: Vec<MusicRow>,
    /// The side list: one row per configured root, in configuration order.
    pub sources: Vec<SourceRow>,
    /// What the projection was made from, shared with the host and with every
    /// later projection and artwork pass.
    pub catalogue: Arc<Catalogue>,
    /// The root the rows describe. A publication made for a scope the person
    /// has since left is projected again rather than shown.
    pub scope: SourceScope,
    /// The configuration the rows were projected under.
    pub configured: SourceSet,
}

/// Projects one publication: the side list, and the content of `scope`.
///
/// Every count and the summary describe exactly what the grid and the list
/// show: a header that counted the whole library while one folder was open
/// would describe something nobody can see.
pub fn project(
    catalogue: &Arc<Catalogue>,
    configured: &SourceSet,
    scope: SourceScope,
    truncated: bool,
    state: Phase,
) -> LibrarySnapshot {
    project_matching(
        catalogue,
        configured,
        scope,
        truncated,
        state,
        &Query::default(),
    )
}

/// The same projection, keeping only what `query` matches. The rule (accents
/// folded, case ignored) is the domain's, so no surface re-implements it.
pub fn project_matching(
    catalogue: &Arc<Catalogue>,
    configured: &SourceSet,
    scope: SourceScope,
    truncated: bool,
    state: Phase,
    query: &Query,
) -> LibrarySnapshot {
    let items: Vec<_> = gallery(
        catalogue,
        scope,
        GalleryFilter::All,
        GalleryOrder::NewestFirst,
    )
    .into_iter()
    .filter(|item| query.matches(&item.display_name))
    .collect();

    let image_count = items
        .iter()
        .filter(|item| item.kind == MediaKind::Image)
        .count();
    let video_count = items.len() - image_count;

    let gallery_rows: Vec<GalleryRow> = items
        .into_iter()
        .map(|item| GalleryRow {
            duration: catalogue
                .get(&item.id)
                .and_then(|record| record.metadata().duration),
            path: item.path,
            name: item.display_name,
            kind: item.kind,
            available: item.available,
        })
        .collect();
    let missing = gallery_rows.iter().filter(|row| !row.available).count();

    let music = MusicLibrary::project(catalogue, scope);
    let music_rows: Vec<MusicRow> = music
        .artists
        .iter()
        .flat_map(|artist| {
            artist.albums.iter().flat_map(move |album| {
                album
                    .tracks
                    .iter()
                    .filter(move |track| {
                        // A track matches on what a person would search by: its
                        // own name, the artist it is under, or the album it is on.
                        query.matches(&track.display_name)
                            || artist
                                .name
                                .as_deref()
                                .is_some_and(|name| query.matches(name))
                            || album
                                .title
                                .as_deref()
                                .is_some_and(|title| query.matches(title))
                    })
                    .map(move |track| MusicRow {
                        path: track.path.clone(),
                        title: track.display_name.clone(),
                        artist: artist.name.clone().unwrap_or_else(unknown_artist),
                        album: album.title.clone().unwrap_or_else(unknown_album),
                        number: track.track_number,
                        duration: track.duration,
                        available: track.available,
                    })
            })
        })
        .collect();

    let counts = source_counts(catalogue);
    let sources = configured
        .sources()
        .iter()
        .map(|source| SourceRow {
            id: source.id(),
            name: source.display_name(),
            location: source.root().to_string_lossy().into_owned(),
            items: counts.get(&source.id()).copied().unwrap_or(0),
        })
        .collect();

    LibrarySnapshot {
        state,
        catalogue: Arc::clone(catalogue),
        scope,
        configured: configured.clone(),
        sources,
        summary: summarize(
            image_count,
            video_count,
            music_rows.len(),
            missing,
            truncated,
            matches!(scope, SourceScope::One(_)),
        ),
        truncated,
        image_count,
        video_count,
        track_count: music_rows.len(),
        gallery: gallery_rows,
        music: music_rows,
    }
}

pub fn unknown_artist() -> String {
    copy::UNKNOWN_ARTIST.to_owned()
}

pub fn unknown_album() -> String {
    copy::UNKNOWN_ALBUM.to_owned()
}

/// How many records each configured root holds: the side list's counts. One
/// pass over the catalogue, no file touched.
pub fn source_counts(catalogue: &Catalogue) -> HashMap<SourceId, usize> {
    let mut counts = HashMap::new();
    for record in catalogue.records() {
        *counts.entry(record.source()).or_insert(0) += 1;
    }
    counts
}

/// How many items the scope holds before any query: the number the hidden
/// count is taken against. Resolves nothing and touches no file.
#[must_use]
pub fn census(catalogue: &Catalogue, scope: SourceScope) -> usize {
    let items = gallery(
        catalogue,
        scope,
        GalleryFilter::All,
        GalleryOrder::NewestFirst,
    )
    .len();
    let music = MusicLibrary::project(catalogue, scope);
    let tracks: usize = music
        .artists
        .iter()
        .flat_map(|artist| artist.albums.iter())
        .map(|album| album.tracks.len())
        .sum();
    items + tracks
}

/// What the header says about what is on screen.
///
/// An empty result tells an empty folder from an empty library, because the
/// library-wide sentence would be a lie told while three other folders hold
/// content; a truncated pass says so instead of reading like an inventory.
pub fn summarize(
    images: usize,
    videos: usize,
    tracks: usize,
    missing: usize,
    truncated: bool,
    scoped: bool,
) -> String {
    if images == 0 && videos == 0 && tracks == 0 {
        return if scoped {
            copy::EMPTY_FOLDER
        } else {
            copy::EMPTY_LIBRARY
        }
        .to_owned();
    }
    let mut parts: Vec<String> = Vec::new();
    if images > 0 {
        parts.push(copy::images(images));
    }
    if videos > 0 {
        parts.push(copy::videos(videos));
    }
    if tracks > 0 {
        parts.push(copy::tracks(tracks));
    }
    if missing > 0 {
        parts.push(copy::missing(missing));
    }
    let counted = parts.join(" · ");
    if truncated {
        format!("{counted} {}", copy::TRUNCATED)
    } else {
        counted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_pluralises_like_qt() {
        assert_eq!(
            summarize(86, 8, 0, 0, false, false),
            "86 imágenes · 8 vídeos"
        );
        assert_eq!(
            summarize(1, 1, 1, 0, false, false),
            "1 imagen · 1 vídeo · 1 pista"
        );
        assert_eq!(
            summarize(2, 1, 0, 1, false, false),
            "2 imágenes · 1 vídeo · 1 sin encontrar"
        );
    }

    #[test]
    fn an_empty_folder_is_not_reported_as_an_empty_library() {
        assert_eq!(summarize(0, 0, 0, 0, false, true), copy::EMPTY_FOLDER);
        assert_eq!(summarize(0, 0, 0, 0, false, false), copy::EMPTY_LIBRARY);
        assert_ne!(copy::EMPTY_FOLDER, copy::EMPTY_LIBRARY);
    }

    #[test]
    fn truncated_scan_adds_the_warning() {
        let summary = summarize(50_000, 0, 0, 0, true, false);
        assert_eq!(
            summary,
            "50000 imágenes (exploración incompleta: se alcanzó un límite)"
        );
        assert!(summary.ends_with(copy::TRUNCATED));
    }

    /// A picture and a track whose names are not valid UTF-8, in a configured
    /// root, catalogued the way a scan would leave them.
    #[cfg(unix)]
    fn catalogue_with_a_name_that_is_not_utf8(
    ) -> Option<(Arc<Catalogue>, SourceSet, PathBuf, PathBuf)> {
        use fluorita_core::{KindSet, MediaId, MediaRecord, SourceIdentity};
        use std::{
            ffi::OsStr,
            os::unix::ffi::OsStrExt,
            time::{Duration, UNIX_EPOCH},
        };

        let root = PathBuf::from("/home/toni/Pictures");
        let mut configured = SourceSet::new();
        let source = configured.add(root.clone(), KindSet::all()).ok()?;
        let picture = root.join(OsStr::from_bytes(b"na\xffme.png"));
        let track = root.join(OsStr::from_bytes(b"na\xffme.flac"));
        let identity = SourceIdentity::new(1_024, UNIX_EPOCH + Duration::from_secs(1_770_000_000));
        let mut catalogue = Catalogue::new();
        for (inode, path, kind) in [
            (10, &picture, MediaKind::Image),
            (11, &track, MediaKind::Audio),
        ] {
            catalogue.upsert(MediaRecord::new(
                MediaId::filesystem(1, inode),
                source,
                path.clone(),
                kind,
                identity,
            ));
        }
        Some((Arc::new(catalogue), configured, picture, track))
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_is_not_utf8_stays_resolvable_and_counted() {
        let Some((catalogue, configured, picture, track)) =
            catalogue_with_a_name_that_is_not_utf8()
        else {
            return;
        };
        let snapshot = project(
            &catalogue,
            &configured,
            SourceScope::All,
            false,
            Phase::Ready,
        );
        assert_eq!(snapshot.gallery.len(), 1);
        assert_eq!(snapshot.music.len(), 1);
        assert_eq!(snapshot.gallery[0].path, picture);
        assert_eq!(snapshot.music[0].path, track);
        assert!(snapshot.gallery[0].name.contains('\u{FFFD}'));
        assert_eq!(
            census(&catalogue, SourceScope::All),
            snapshot.gallery.len() + snapshot.music.len()
        );
        // The side list counts every record of the root, whatever the query.
        assert_eq!(snapshot.sources.len(), 1);
        assert_eq!(snapshot.sources[0].items, 2);
        let hidden = project_matching(
            &catalogue,
            &configured,
            SourceScope::All,
            false,
            Phase::Ready,
            &Query::new("zzz"),
        );
        assert!(hidden.gallery.is_empty() && hidden.music.is_empty());
        assert_eq!(hidden.sources[0].items, 2);
    }
}
