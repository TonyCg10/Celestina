// language-contract: allow-non-english (tests cite the window copy; workers match localised XDG folder names)
//! The library window's tests: the model's rules, and the views through the
//! real control surface over a catalogue built in memory.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, UNIX_EPOCH},
};

use celestina_app::{
    controls::{icon_labels, testing},
    App, ControlSurface, Key, SurfaceLook, ViewCx,
};
use celestina_media::media_cell::check_key;
use celestina_paint::Theme;
use celestina_ui::{Tree, View, ViewKind};
use fluorita_core::{
    Catalogue, KindSet, MediaId, MediaKind, MediaMetadata, MediaRecord, SourceId, SourceIdentity,
    SourceScope, SourceSet,
};

use crate::{
    app::Fluorita,
    copy,
    gallery::{self, cell_key},
    library::{
        project::{project, Phase},
        Effect, Escaped, Event, Library, SEARCH_DEBOUNCE,
    },
    music::{self, track_key},
    sidebar, topbar,
};

/// One catalogued file: its path, kind, and for a track its tags.
pub(crate) struct File {
    path: &'static str,
    kind: MediaKind,
    artist: Option<&'static str>,
    album: Option<&'static str>,
    number: Option<u32>,
}

pub(crate) const fn file(path: &'static str, kind: MediaKind) -> File {
    File {
        path,
        kind,
        artist: None,
        album: None,
        number: None,
    }
}

pub(crate) const fn track(path: &'static str, artist: &'static str, number: u32) -> File {
    File {
        path,
        kind: MediaKind::Audio,
        artist: Some(artist),
        album: Some("Album"),
        number: Some(number),
    }
}

/// A library that scanned `roots` (each a folder and its files), as the walk
/// would have published it.
pub(crate) fn loaded(roots: &[(&str, &[File])]) -> Library {
    let mut sources = SourceSet::new();
    let mut catalogue = Catalogue::new();
    let mut inode = 0;
    for (root, files) in roots {
        let Ok(id) = sources.add(PathBuf::from(root), KindSet::all()) else {
            continue;
        };
        for file in *files {
            inode += 1;
            let record = MediaRecord::new(
                MediaId::filesystem(1, inode),
                id,
                PathBuf::from(file.path),
                file.kind,
                SourceIdentity::new(10, UNIX_EPOCH + Duration::from_secs(1_700_000_000 + inode)),
            )
            .with_metadata(MediaMetadata {
                artist: file.artist.map(str::to_owned),
                album: file.album.map(str::to_owned),
                track_number: file.number,
                duration: Some(Duration::from_secs(95)),
                ..MediaMetadata::default()
            });
            catalogue.upsert(record);
        }
    }
    let mut library = Library::new();
    library.start_scan(None);
    let snapshot = project(
        &Arc::new(catalogue),
        &sources,
        SourceScope::All,
        false,
        Phase::Ready,
    );
    library.on_event(Event::Applied {
        generation: library.generation(),
        snapshot: Box::new(snapshot),
    });
    library
}

pub(crate) const PICTURES: &[File] = &[
    file("/mnt/pictures/a.png", MediaKind::Image),
    file("/mnt/pictures/b.jpg", MediaKind::Image),
    file("/mnt/pictures/clip.mkv", MediaKind::Video),
];
pub(crate) const MUSIC: &[File] = &[
    track("/mnt/music/one.flac", "Ana", 1),
    track("/mnt/music/two.flac", "Ana", 2),
    track("/mnt/music/three.flac", "Beto", 1),
];

pub(crate) fn both() -> Library {
    loaded(&[("/mnt/pictures", PICTURES), ("/mnt/music", MUSIC)])
}

pub(crate) fn app_with(library: Library) -> Fluorita {
    let mut app = Fluorita::new(Vec::new(), None);
    *app.library_mut() = library;
    app
}

pub(crate) fn view_of(app: &Fluorita, size: (f32, f32)) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        App::view(app, cx)
    })
}

pub(crate) fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    testing::texts(view, &mut out);
    out
}

pub(crate) fn has_key(view: &View, key: Key) -> bool {
    view.key == key || view.children.iter().any(|child| has_key(child, key))
}

fn position(texts: &[String], wanted: &str) -> Option<usize> {
    texts.iter().position(|text| text == wanted)
}

fn asked_job(effects: &[Effect]) -> Option<&crate::library::ProjectJob> {
    effects.iter().find_map(|effect| match effect {
        Effect::Project(job) => Some(job),
        _ => None,
    })
}

fn path_of(index: usize, library: &Library) -> PathBuf {
    library.gallery()[index].path.clone()
}

#[test]
fn side_list_shows_all_then_roots_with_counts() {
    let app = app_with(both());
    let texts = texts_of(&view_of(&app, (960.0, 640.0)));
    let all = position(&texts, copy::ALL);
    let pictures = position(&texts, "pictures");
    let music = position(&texts, "music");
    let add = position(&texts, copy::ADD_FOLDER);
    assert!(
        all < pictures && pictures < music && music < add,
        "{texts:?}"
    );
    assert!(all.is_some());
    // The count sits after each root's name: three files, then three tracks.
    let pictures = pictures.unwrap_or(0);
    assert_eq!(texts.get(pictures + 1).map(String::as_str), Some("3"));
    let music = music.unwrap_or(0);
    assert_eq!(texts.get(music + 1).map(String::as_str), Some("3"));
}

#[test]
fn narrow_window_uses_the_rail_and_search_button() {
    let app = app_with(both());
    let wide = view_of(&app, (960.0, 640.0));
    assert!(has_key(&wide, topbar::search_field_key()));
    assert!(!has_key(&wide, topbar::search_button_key()));

    let narrow = view_of(&app, (420.0, 320.0));
    let texts = texts_of(&narrow);
    // The side list's rows carry no words: only the bar's title says "Todo".
    let titled = |texts: &[String]| texts.iter().filter(|text| *text == copy::ALL).count();
    assert_eq!(titled(&texts), 1, "{texts:?}");
    assert_eq!(titled(&texts_of(&wide)), 2);
    assert!(position(&texts, copy::ADD_FOLDER).is_none());
    assert!(!has_key(&narrow, topbar::search_field_key()));
    assert!(has_key(&narrow, topbar::search_button_key()));
    assert_eq!(
        testing::label_in(&narrow, topbar::search_button_key()).as_deref(),
        Some(copy::SEARCH)
    );
    assert!(icon_labels(&narrow).unlabelled.is_empty());

    // The button opens the same field.
    let mut app = app;
    app.open_search();
    assert!(has_key(
        &view_of(&app, (420.0, 320.0)),
        topbar::search_field_key()
    ));
    assert_eq!(sidebar::width_of(420.0), 56.0);
}

#[test]
fn summary_is_in_the_title_bar() {
    let app = app_with(both());
    let texts = texts_of(&view_of(&app, (960.0, 640.0)));
    assert!(
        position(&texts, "2 imágenes · 1 vídeo · 3 pistas").is_some(),
        "{texts:?}"
    );
}

#[test]
fn truncated_scan_adds_the_warning_in_the_header() {
    let mut library = both();
    library.start_scan(None);
    let Some(snapshot) = ({
        let catalogue = Arc::clone(library.catalogue());
        let configured = library.configured().clone();
        Some(project(
            &catalogue,
            &configured,
            SourceScope::All,
            true,
            Phase::Ready,
        ))
    }) else {
        return;
    };
    library.on_event(Event::Applied {
        generation: library.generation(),
        snapshot: Box::new(snapshot),
    });
    let texts = texts_of(&view_of(&app_with(library), (960.0, 640.0)));
    assert!(
        texts
            .iter()
            .any(|text| text.ends_with("(exploración incompleta: se alcanzó un límite)")),
        "{texts:?}"
    );
}

#[test]
fn search_filters_after_150ms_and_escape_clears() {
    let mut library = both();
    let start = Instant::now();
    library.type_query("a", start);
    assert!(library.tick(start + SEARCH_DEBOUNCE / 2).is_empty());
    assert!(library.wake_in(start + SEARCH_DEBOUNCE / 2).is_some());
    // A second keystroke restarts the wait.
    library.type_query("ab", start + SEARCH_DEBOUNCE / 2);
    assert!(library.tick(start + SEARCH_DEBOUNCE).is_empty());
    let effects = library.tick(start + SEARCH_DEBOUNCE / 2 + SEARCH_DEBOUNCE);
    let asked: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Project(job) => Some(job.text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(asked, vec!["ab".to_owned()]);
    assert_eq!(library.query(), "ab");
    assert!(library.wake_in(start + Duration::from_secs(1)).is_none());

    // The projection of "ab" lands; Escape then clears at once, with no wait,
    // and says what it cleared.
    let landed = asked_job(&effects).map(|job| {
        project(
            &job.catalogue,
            &job.configured,
            job.scope,
            false,
            Phase::Ready,
        )
    });
    if let (Some(snapshot), Some(ticket)) = (landed, asked_job(&effects).map(|job| job.ticket)) {
        library.on_event(Event::Projected {
            ticket,
            snapshot: Box::new(snapshot),
            total: 3,
        });
    }
    let (cleared, effects) = library.escape();
    assert_eq!(cleared, Escaped::Query);
    assert_eq!(library.query(), "");
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::Project(job) if job.text.is_empty())));
    // Nothing left to clear.
    assert_eq!(library.escape().0, Escaped::Nothing);
}

#[test]
fn ctrl_click_toggles_and_click_opens() {
    let mut library = both();
    let first = path_of(0, &library);
    let opened = library.cell_clicked(0, false);
    assert_eq!(opened, vec![Effect::Open(first.clone())]);
    assert_eq!(library.selection_count(), 0);

    let toggled = library.cell_clicked(0, true);
    assert!(!toggled
        .iter()
        .any(|effect| matches!(effect, Effect::Open(_))));
    assert!(library.is_selected(&first));
}

#[test]
fn selecting_turns_clicks_into_toggles() {
    let mut library = both();
    library.toggle(0);
    assert_eq!(library.selection_count(), 1);
    // A plain click on another cell now toggles it instead of opening it.
    let effects = library.cell_clicked(1, false);
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::Open(_))));
    assert_eq!(library.selection_count(), 2);
    // And on a selected one takes it back out.
    library.cell_clicked(0, false);
    library.cell_clicked(1, false);
    assert_eq!(library.selection_count(), 0);
    assert!(library
        .cell_clicked(2, false)
        .iter()
        .any(|effect| matches!(effect, Effect::Open(_))));

    // While anything is selected every cell shows its checkbox.
    let mut app = app_with(both());
    let all_have_checks = |app: &Fluorita| {
        let view = view_of(app, (960.0, 640.0));
        (0..3).all(|index| {
            let key = cell_key(&path_of(index, app.library()));
            has_key(&view, check_key(key))
        })
    };
    assert!(!all_have_checks(&app));
    app.library_mut().toggle(0);
    assert!(all_have_checks(&app));
    // Escape clears the selection, with the checks.
    assert_eq!(app.library_mut().escape().0, Escaped::Selection);
    assert!(!all_have_checks(&app));
}

#[test]
fn music_rows_group_by_artist_with_numbers() {
    let library = loaded(&[("/mnt/music", MUSIC)]);
    let items = music::items(library.music());
    assert_eq!(
        items,
        vec![
            music::Item::Header("Ana".to_owned()),
            music::Item::Track(0),
            music::Item::Track(1),
            music::Item::Header("Beto".to_owned()),
            music::Item::Track(2),
        ]
    );
    let app = app_with(library);
    let texts = texts_of(&view_of(&app, (960.0, 640.0)));
    let ana = position(&texts, "ANA");
    let beto = position(&texts, "BETO");
    assert!(ana < beto && ana.is_some(), "{texts:?}");
    // Each row carries its title, album and number; Ana's second track
    // carries a 2, and the list shows the duration as m:ss.
    assert!(position(&texts, "two").is_some());
    assert!(position(&texts, "2").is_some());
    assert!(position(&texts, "1:35").is_some());
}

#[test]
fn playing_row_shows_the_equaliser() {
    let mut library = loaded(&[("/mnt/music", MUSIC)]);
    let playing = PathBuf::from("/mnt/music/two.flac");
    library.set_playing(Some(playing.clone()));
    let app = app_with(library);
    let view = view_of(&app, (960.0, 640.0));
    assert!(has_key(&view, music::equaliser_key(&playing)));
    assert!(!has_key(
        &view,
        music::equaliser_key(Path::new("/mnt/music/one.flac"))
    ));
    // The playing row shows no number: the equaliser stands in its place.
    let texts = texts_of(&view);
    assert_eq!(texts.iter().filter(|text| text.as_str() == "2").count(), 0);
}

#[test]
fn images_and_music_split_two_to_one() {
    assert_eq!(gallery::split(600.0, true, true), (400.0, 200.0));
    assert_eq!(gallery::split(600.0, true, false), (600.0, 0.0));
    assert_eq!(gallery::split(600.0, false, true), (0.0, 600.0));

    let app = app_with(both());
    let size = (960.0, 640.0);
    let tree = testing::laid_out(view_of(&app, size), size);
    let gallery_rect = testing::rect_of(&tree, gallery::area_key());
    let music_rect = testing::rect_of(&tree, music::area_key());
    assert!(
        (gallery_rect.h - 2.0 * music_rect.h).abs() <= 1.0,
        "{} vs {}",
        gallery_rect.h,
        music_rect.h
    );
}

#[test]
fn the_music_list_sits_on_a_padded_card_and_its_rows_stay_hittable() {
    let app = app_with(loaded(&[("/mnt/music", MUSIC)]));
    let size = (960.0, 640.0);
    let tree = testing::laid_out(view_of(&app, size), size);
    let pad = Theme::dark().metrics.plate_padding;
    let card = testing::rect_of(&tree, music::area_key());
    let list = testing::rect_of(&tree, music::list_key());
    assert!(
        (list.h - music::viewport(card.h, pad)).abs() <= 1.0,
        "{list:?} {card:?}"
    );
    assert!((list.x - card.x - pad).abs() <= 1.0 && (list.y - card.y - pad).abs() <= 1.0);
    let first = app.library().music()[0].path.clone();
    let row = testing::rect_of(&tree, track_key(&first));
    assert!(row.x >= card.x + pad - 1.0 && row.x + row.w <= card.x + card.w - pad + 1.0);
    assert!(
        row.y >= list.y - 1.0 && row.y + row.h <= list.y + list.h + 1.0,
        "{row:?}"
    );
}

#[test]
fn remove_folder_keeps_files() {
    let scratch = crate::test_support::Scratch::new("remove-folder");
    let photo = scratch.write("pictures/keep.png", b"x");
    let root = scratch.path().join("pictures");
    let mut sources = SourceSet::new();
    let Some(id) = crate::test_support::ok(sources.add(root, KindSet::all())) else {
        return;
    };
    let mut catalogue = Catalogue::new();
    catalogue.upsert(MediaRecord::new(
        MediaId::filesystem(1, 1),
        id,
        photo.clone(),
        MediaKind::Image,
        SourceIdentity::new(1, UNIX_EPOCH),
    ));
    let mut library = Library::new();
    library.start_scan(None);
    let snapshot = project(
        &Arc::new(catalogue),
        &sources,
        SourceScope::One(id),
        false,
        Phase::Ready,
    );
    library.on_event(Event::Applied {
        generation: library.generation(),
        snapshot: Box::new(snapshot),
    });
    library.select_source(Some(id));
    assert_eq!(library.selected(), Some(id));

    let effects = library.remove_folder(id);

    // The root goes from the configuration and the selection falls back to
    // everything; the walk that follows is told the new set.
    assert_eq!(library.selected(), None);
    assert!(library.configured().sources().is_empty());
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Scan { configured: Some(set), .. } if set.sources().is_empty()
    )));
    // Not one file was touched.
    assert!(photo.is_file());
    // A root that is not configured is not removed twice.
    assert!(library.remove_folder(id).is_empty());
    let _: SourceId = id;
}

#[test]
fn a_stale_walk_publishes_nothing() {
    let mut library = both();
    let rows = library.gallery().len();
    let old = library.generation();
    library.start_scan(None);
    library.on_event(Event::Applied {
        generation: old,
        snapshot: Box::default(),
    });
    assert_eq!(library.gallery().len(), rows);
    assert_eq!(library.phase(), Phase::Scanning);
}

#[test]
fn only_one_folder_chooser_opens_at_a_time() {
    let mut library = Library::new();
    assert_eq!(library.add_folder(None), vec![Effect::ChooseFolder(None)]);
    assert!(library.choosing_folder());
    assert!(library.add_folder(None).is_empty());
    library.on_event(Event::FolderChosen {
        chosen: None,
        notice: String::new(),
    });
    assert!(!library.choosing_folder());
}

#[test]
fn every_icon_control_of_the_library_has_a_label() {
    let app = app_with(both());
    for width in [960.0, 420.0] {
        let found = icon_labels(&view_of(&app, (width, 640.0)));
        assert!(
            found.unlabelled.is_empty(),
            "{width}: {:?}",
            found.unlabelled
        );
    }
    let _: Option<ViewKind> = None;
    let _: Option<Key> = Some(track_key(Path::new("/x")));
}

#[test]
fn scrolling_cancels_offscreen_requests() {
    use crate::thumbnails::{Pictures, Want};
    use celestina_app::pictures::Loader;

    let want = |keys: std::ops::Range<u64>| -> Vec<Want> {
        keys.map(|key| Want {
            key,
            path: PathBuf::from(format!("/mnt/pictures/{key}.png")),
            target: (170, 170),
        })
        .collect()
    };
    // A decode that answers at once with nothing: the requests stay awaited
    // until a poll gives them out, which is what a scroll must withdraw.
    let mut pictures = Pictures::with_loader(Loader::with_decode(1, |_, _| None));
    assert!(pictures.sync(&want(0..6)).is_empty());
    assert_eq!(pictures.pending(), 6);
    // The window scrolled: only the last two cells are in view now.
    assert!(pictures.sync(&want(4..6)).is_empty());
    assert_eq!(pictures.pending(), 2);
    // Asking again for what is already asked starts nothing new.
    pictures.sync(&want(4..6));
    assert_eq!(pictures.pending(), 2);
    assert!(pictures.drain().is_empty());
    assert_eq!(pictures.pending(), 0);
}

#[test]
fn grid_fills_the_row() {
    let files: Vec<File> = (0..40)
        .map(|index| File {
            path: Box::leak(format!("/mnt/pictures/{index}.png").into_boxed_str()),
            kind: MediaKind::Image,
            artist: None,
            album: None,
            number: None,
        })
        .collect();
    let library = loaded(&[("/mnt/pictures", &files)]);
    let columns_at = |width: f32| gallery::LAYOUT.columns(width);
    let app = app_with(library);
    for size in [(1280.0, 800.0), (2560.0, 1440.0)] {
        let tree = testing::laid_out(view_of(&app, size), size);
        let area = testing::rect_of(&tree, gallery::area_key());
        let columns = columns_at(area.w);
        let first = testing::rect_of(&tree, cell_key(&path_of(0, app.library())));
        let last = testing::rect_of(&tree, cell_key(&path_of(columns - 1, app.library())));
        assert!(first.w <= 240.0, "{size:?}: {first:?}");
        let short = area.x + area.w - (last.x + last.w);
        assert!(
            (0.0..columns as f32).contains(&short),
            "{size:?}: row ends {short} px short in {area:?}"
        );
    }
}

#[test]
fn only_built_cells_want_pictures() {
    let files: Vec<File> = (0..400)
        .map(|index| File {
            path: Box::leak(format!("/mnt/pictures/{index}.png").into_boxed_str()),
            kind: MediaKind::Image,
            artist: None,
            album: None,
            number: None,
        })
        .collect();
    let mut library = loaded(&[("/mnt/pictures", &files)]);
    let area = (960.0 - 208.0 - 24.0, 400.0);
    let top = gallery::visible(&library, area);
    assert_eq!(top.start, 0);
    assert!(top.end < 100, "{top:?}: a screen of cells, not the library");
    assert_eq!(gallery::wants(&library, area).len(), top.len());

    // Scrolled to the end, the first cells are no longer wanted.
    let scroll = library.grid.scroll_mut();
    scroll.set_extent(30_000.0, area.1);
    scroll.scroll_to_end();
    scroll.tick(Instant::now(), true);
    let bottom = gallery::visible(&library, area);
    assert!(bottom.start > top.end, "{bottom:?} after {top:?}");
    assert_eq!(bottom.end, 400);
}

#[test]
fn clicks_reach_the_library() {
    let mut app = app_with(both());
    let id = app.library().sources()[0].id;
    // A folder's row shows that folder; the first row shows every folder.
    let key = sidebar::folder_key(0);
    let reaction = app.react(&celestina_app::UiEvent::Click(key), false);
    assert!(reaction
        .effects
        .iter()
        .any(|e| matches!(e, Effect::Project(_))));
    assert_eq!(app.library().selected(), Some(id));
    app.react(&celestina_app::UiEvent::Click(sidebar::all_key()), false);
    assert_eq!(app.library().selected(), None);

    // A cell opens; its checkbox toggles; Ctrl on a cell toggles.
    let first = path_of(0, app.library());
    let cell = cell_key(&first);
    let opened = app.react(&celestina_app::UiEvent::Click(cell), false);
    assert_eq!(opened.effects, vec![Effect::Open(first.clone())]);
    app.react(&celestina_app::UiEvent::Click(check_key(cell)), false);
    assert!(app.library().is_selected(&first));
    app.react(&celestina_app::UiEvent::Click(cell), false);
    assert!(
        !app.library().is_selected(&first),
        "selecting: a click toggles"
    );
    app.react(&celestina_app::UiEvent::Click(cell), true);
    assert!(app.library().is_selected(&first));
    // Escape takes the selection back.
    let escape = app.react(&celestina_app::UiEvent::Escape, false);
    assert!(escape.redraw && !app.library().is_selected(&first));

    // A track opens on a click.
    let track = app.library().music()[1].path.clone();
    let played = app.react(&celestina_app::UiEvent::Click(track_key(&track)), false);
    assert_eq!(played.effects, vec![Effect::Open(track)]);
}

#[test]
fn delete_on_a_folder_asks_for_its_menu_and_the_wheel_scrolls_the_list_under_it() {
    let mut app = app_with(both());
    let key = sidebar::folder_key(1);
    let id = app.library().sources()[1].id;
    let reaction = app.react(
        &celestina_app::UiEvent::Key(key, celestina_ui::ListKey::Delete, Default::default()),
        false,
    );
    assert_eq!(reaction.folder_menu, Some((key, id)));

    // Hovering a track sends a wheel turn over the gap to the music list.
    let track = app.library().music()[0].path.clone();
    app.react(
        &celestina_app::UiEvent::HoverChanged(track_key(&track), true),
        false,
    );
    app.library_mut()
        .list
        .scroll_mut()
        .set_extent(5_000.0, 200.0);
    let turned = app.react(
        &celestina_app::UiEvent::Scroll(Key::named("gap"), 0.0, 40.0),
        false,
    );
    assert!(turned.redraw);
}

#[test]
fn a_chosen_folder_is_added_selected_and_walked() {
    let mut library = Library::new();
    library.add_folder(None);
    let effects = library.on_event(Event::FolderChosen {
        chosen: Some(PathBuf::from("/mnt/new")),
        notice: String::new(),
    });
    assert!(!library.choosing_folder());
    assert_eq!(library.configured().sources().len(), 1);
    assert_eq!(
        library.selected(),
        library.configured().sources().first().map(|s| s.id())
    );
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Scan {
            configured: Some(_),
            ..
        }
    )));
    // A folder the domain refuses says why and walks nothing.
    library.add_folder(None);
    let refused = library.on_event(Event::FolderChosen {
        chosen: Some(PathBuf::from("relative")),
        notice: String::new(),
    });
    assert!(refused.is_empty());
    assert_eq!(
        library.folder_notice(),
        Some(copy::rejected(fluorita_core::SourceRejected::NotAbsolute))
    );
}

#[test]
fn the_record_goes_only_when_the_trash_move_is_confirmed() {
    let mut library = both();
    let path = path_of(0, &library);
    let asked = library.trash(&path);
    assert_eq!(asked, vec![Effect::Trash(path.clone())]);
    // One move at a time, and a path the library does not hold is refused.
    assert!(library.trash(&path).is_empty());
    let kept = library.on_event(Event::Trashed {
        path: path.clone(),
        notice: copy::TRASH_FAILED.to_owned(),
    });
    assert!(kept.is_empty());
    assert!(library.catalogue().find_by_path(&path).is_some());
    assert_eq!(library.item_notice(), Some(copy::TRASH_FAILED));

    library.trash(&path);
    let moved = library.on_event(Event::Trashed {
        path: path.clone(),
        notice: String::new(),
    });
    assert!(library.catalogue().find_by_path(&path).is_none());
    assert!(moved
        .iter()
        .any(|effect| matches!(effect, Effect::Project(_))));
    assert!(library.trash(Path::new("/nowhere/x.png")).is_empty());
    assert_eq!(library.item_notice(), Some(copy::ITEM_GONE));
}

#[test]
fn pointer_releases_reach_the_library_with_ctrl_and_the_menu() {
    use celestina_ui::{KeyMods, PointerButton, PointerEvent, PointerPhase};
    let mut app = app_with(both());
    let first = path_of(0, app.library());
    let release = |button, ctrl| {
        celestina_app::UiEvent::Pointer(
            cell_key(&first),
            PointerEvent {
                phase: PointerPhase::Release,
                pos: (10.0, 10.0),
                button: Some(button),
                mods: KeyMods { shift: false, ctrl },
                clicks: 1,
            },
        )
    };
    let opened = app.react(&release(PointerButton::Left, false), false);
    assert_eq!(opened.effects, vec![Effect::Open(first.clone())]);
    let toggled = app.react(&release(PointerButton::Left, true), false);
    assert!(toggled.effects.is_empty());
    assert!(
        app.library().is_selected(&first),
        "ctrl reached cell_clicked"
    );
    let menu = app.react(&release(PointerButton::Right, false), false);
    assert_eq!(menu.item_menu, Some(first.clone()));
    // The Menu key asks for the cursor's cell.
    assert!(app.ask_cursor_menu());
    assert_eq!(app.item_menu(), Some(&first));
}

#[test]
fn the_content_swaps_when_its_kind_changes_and_stays_when_it_does_not() {
    use crate::app::content_key;
    assert_eq!(
        content_key(true, false, None),
        content_key(true, false, None)
    );
    assert_ne!(
        content_key(true, false, None),
        content_key(true, true, None)
    );
    assert_ne!(
        content_key(true, false, None),
        content_key(false, true, None)
    );
}

#[test]
fn nav_is_the_shared_list_with_counts() {
    let app = app_with(both());
    let view = view_of(&app, (960.0, 640.0));
    // Items are the shared list's keys: "Todo", then one per folder.
    assert!(has_key(&view, sidebar::all_key()));
    assert!(has_key(&view, sidebar::folder_key(0)));
    assert!(has_key(&view, sidebar::folder_key(1)));
    assert!(has_key(
        &view,
        celestina_app::nav::root_key(sidebar::PREFIX)
    ));
    // The plate is the shared one: 232 less the window margin.
    assert_eq!(sidebar::width_of(960.0), 232.0);
}

#[test]
fn add_folder_is_the_nav_footer() -> Result<(), String> {
    let app = app_with(both());
    let view = view_of(&app, (960.0, 640.0));
    let root = find(&view, celestina_app::nav::root_key(sidebar::PREFIX)).ok_or("no side list")?;
    assert!(
        has_key(root, sidebar::add_key()),
        "the footer is inside the card"
    );
    let rail = view_of(&app, (420.0, 320.0));
    let root = find(&rail, celestina_app::nav::root_key(sidebar::PREFIX)).ok_or("no rail")?;
    assert!(has_key(root, sidebar::add_key()));
    Ok(())
}

#[test]
fn nav_footer_elides() -> Result<(), String> {
    let app = app_with(both());
    let theme = Theme::dark().scaled(1.3);
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (960.0, 640.0),
        text_scale: 1.3,
        reduced_motion: true,
    };
    let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        App::view(&app, cx)
    });
    let add = find(&view, sidebar::add_key()).ok_or("no add button")?;
    let shown = texts_of(add);
    assert!(
        shown.iter().any(|t| t.ends_with(celestina_ui::ELLIPSIS)),
        "{shown:?}"
    );
    Ok(())
}

#[test]
fn album_heading_is_a_section() {
    let app = app_with(loaded(&[("/mnt/music", MUSIC)]));
    let view = view_of(&app, (960.0, 640.0));
    let texts = texts_of(&view);
    assert!(position(&texts, "ANA").is_some(), "{texts:?}");
    assert!(position(&texts, "Ana").is_none(), "{texts:?}");
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}
