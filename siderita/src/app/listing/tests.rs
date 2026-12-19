// language-contract: allow-non-english
// The tests read the Spanish context pills, notices and section names.

//! The Trash and the search through the app: on temporary folders, a Trash
//! of their own read through a stand-in source, and inline workers.

use std::{
    ffi::OsString,
    fs,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use celestina_app::UiEvent;
use siderita_ops::TrashEntry;

use crate::{
    app::Siderita,
    trash::Source,
    window::{
        card::{self, SearchEnd},
        side::{self, Section, SideData},
        views::Group,
        Location,
    },
};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(label: &str) -> Temp {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!(
        "siderita-listing-{label}-{}-{nanos}",
        std::process::id()
    ));
    assert!(fs::create_dir_all(&dir).is_ok());
    Temp(dir)
}

/// A Trash of the test's own (`trash/files`, `trash/info`) holding `name`,
/// recorded as coming from `origin`.
fn trashed(temp: &Temp, name: &str, origin: &Path) {
    let root = temp.0.join("trash");
    assert!(fs::create_dir_all(root.join("files")).is_ok());
    assert!(fs::create_dir_all(root.join("info")).is_ok());
    assert!(fs::write(root.join("files").join(name), b"dentro").is_ok());
    let record = format!(
        "[Trash Info]\nPath={}\nDeletionDate=2026-07-21T18:04:09\n",
        origin.join(name).display()
    );
    assert!(fs::write(root.join("info").join(format!("{name}.trashinfo")), record).is_ok());
}

/// The test's Trash as `siderita-ops` would list it.
fn source(temp: &Temp, origin: &Path) -> Source {
    let root = temp.0.join("trash");
    let origin = origin.to_path_buf();
    Arc::new(move || {
        let mut entries = Vec::new();
        for item in
            fs::read_dir(root.join("info")).map_or_else(|_| Vec::new(), |d| d.flatten().collect())
        {
            let name = item.file_name().to_string_lossy().replace(".trashinfo", "");
            entries.push(TrashEntry {
                info: item.path(),
                trashed: root.join("files").join(&name),
                original: origin.join(&name),
                unrestorable: None,
                deletion_date: "2026-07-21T18:04:09".to_owned(),
                name,
            });
        }
        Ok(entries)
    })
}

fn started(temp: &Temp, folder: &Path) -> Siderita {
    let now = Instant::now();
    let mut app = Siderita::detached(folder.to_path_buf());
    app.start(now);
    app.pump(now);
    app.window_mut().side = SideData::catalogue(folder);
    let _ = app.take_effects();
    let _ = temp;
    app
}

fn click(app: &mut Siderita, key: celestina_app::Key) {
    app.handle(&UiEvent::Click(key), Instant::now());
}

fn trash_row(app: &Siderita) -> Result<celestina_app::Key, Box<dyn std::error::Error>> {
    let at = app
        .window()
        .side
        .places
        .iter()
        .position(|row| row.target == Location::Trash)
        .ok_or("a Papelera row")?;
    Ok(side::row_key(Section::Places, at))
}

#[test]
fn trash_lists_and_restores() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("trash");
    let origin = temp.0.join("origen");
    assert!(fs::create_dir_all(&origin).is_ok());
    trashed(&temp, "nota.txt", &origin);
    let mut app = started(&temp, &origin);
    app.set_trash_source(source(&temp, &origin));
    let now = Instant::now();

    let row = trash_row(&app)?;
    click(&mut app, row);
    assert_eq!(app.window().location, Location::Trash);
    app.pump(now);
    let listed = &app.window().entries;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path, temp.0.join("trash/files/nota.txt"));
    assert_eq!(
        listed[0].subtitle.as_deref(),
        Some(origin.join("nota.txt").to_string_lossy().as_ref())
    );
    assert!(listed[0].deleted.is_some());
    let header = card::context(&app.window().location, 1, app.window().search_status, false)
        .ok_or("the Trash has a header")?;
    assert_eq!(header.text, "Papelera  ·  1");

    // A folder landing (a watcher's rescan) does not pull the window out.
    app.changed(Some(origin.clone()), now);
    app.pump(now);
    assert_eq!(app.window().location, Location::Trash);
    assert_eq!(app.window().entries.len(), 1);

    // «Restaurar todo» puts it back and the listing follows.
    click(&mut app, card::restore_all_key());
    app.pump(now);
    app.pump(now);
    assert_eq!(
        fs::read(origin.join("nota.txt")).ok().as_deref(),
        Some(&b"dentro"[..])
    );
    assert!(app.window().entries.is_empty());
    assert_eq!(app.window().location, Location::Trash);

    // Back returns to the folder without a read.
    click(&mut app, card::back_key());
    assert_eq!(app.window().location, Location::Folder(origin));
    assert!(app.window().entries.iter().any(|e| e.name() == "nota.txt"));
    Ok(())
}

#[test]
fn empty_trash_asks_in_two_steps() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("empty");
    let origin = temp.0.join("origen");
    assert!(fs::create_dir_all(&origin).is_ok());
    trashed(&temp, "uno.txt", &origin);
    trashed(&temp, "dos.txt", &origin);
    let mut app = started(&temp, &origin);
    app.set_trash_source(source(&temp, &origin));
    let now = Instant::now();
    let row = trash_row(&app)?;
    click(&mut app, row);
    app.pump(now);
    assert_eq!(app.window().entries.len(), 2);

    // The first press only asks.
    click(&mut app, card::empty_trash_key());
    app.pump(now);
    assert!(app.window().trash_confirming);
    assert_eq!(app.window().entries.len(), 2);
    assert!(temp.0.join("trash/files/uno.txt").exists());
    let asking = card::context(&app.window().location, 2, app.window().search_status, true)
        .ok_or("a header")?;
    assert_eq!(asking.text, "¿Vaciar? No se puede deshacer");

    // Escape takes it back and nothing is deleted.
    app.handle(&UiEvent::Escape, now);
    assert!(!app.window().trash_confirming);
    app.pump(now);
    assert!(temp.0.join("trash/files/uno.txt").exists());

    // The second press, on the same button, deletes everything listed.
    click(&mut app, card::empty_trash_key());
    click(&mut app, card::empty_trash_key());
    assert!(!app.window().trash_confirming);
    app.pump(now);
    app.pump(now);
    assert!(!temp.0.join("trash/files/uno.txt").exists());
    assert!(!temp.0.join("trash/files/dos.txt").exists());
    assert!(app.window().entries.is_empty());
    Ok(())
}

/// A folder with two matches at its top, one deeper and one that is not.
fn searchable(temp: &Temp) -> PathBuf {
    let dir = temp.0.join("raiz");
    assert!(fs::create_dir_all(dir.join("sub")).is_ok());
    for name in ["informe.txt", "Informe-2.md", "otro.txt"] {
        assert!(fs::write(dir.join(name), b"x").is_ok());
    }
    assert!(fs::write(dir.join("sub/informe-3.txt"), b"x").is_ok());
    dir
}

fn run_search(app: &mut Siderita, query: &str) {
    let now = Instant::now();
    app.window_mut().search_edited(query.to_owned(), now);
    app.window_mut().search_query = Some(query.to_owned());
    app.run_search_query();
}

#[test]
fn search_reports_its_scope() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("search");
    let dir = searchable(&temp);
    // A name that is not UTF-8 is a result by its bytes.
    let latin1 = dir.join(PathBuf::from(OsString::from_vec(
        b"informe-\xe9.txt".to_vec(),
    )));
    assert!(fs::write(&latin1, b"x").is_ok());
    let mut app = started(&temp, &dir);
    let now = Instant::now();

    run_search(&mut app, "informe");
    assert_eq!(
        app.window().location,
        Location::Search {
            query: "informe".to_owned()
        }
    );
    let running = card::context(&app.window().location, 0, app.window().search_status, false)
        .ok_or("a header")?;
    assert_eq!(running.text, "Buscando «informe»…");
    assert!(running.controls.iter().any(|c| c.key == card::stop_key()));

    app.pump(now);
    let status = app.window().search_status;
    assert_eq!((status.running, status.hits, status.folders), (false, 4, 2));
    assert_eq!(status.end, SearchEnd::Done);
    let done = card::context(&app.window().location, 4, status, false).ok_or("a header")?;
    assert_eq!(
        done.text,
        "«informe» · 4 coincidencias · 2 carpetas exploradas"
    );
    assert!(!done.controls.iter().any(|c| c.key == card::stop_key()));

    // Sectioned: this folder first, then deeper, each by name; the subtitle
    // is the containing folder; the Latin-1 name keeps its bytes.
    let listed = app.window().listed();
    let sections: Vec<_> = listed.iter().map(|e| e.section).collect();
    assert_eq!(
        sections,
        [
            Some(Group::Here),
            Some(Group::Here),
            Some(Group::Here),
            Some(Group::Deeper)
        ]
    );
    assert_eq!(
        listed[3].subtitle.as_deref(),
        Some(dir.join("sub").to_string_lossy().as_ref())
    );
    assert!(listed.iter().any(|e| e.path == latin1));

    // The close button returns to the folder and its own rows.
    click(&mut app, card::close_key());
    assert_eq!(app.window().location, Location::Folder(dir));
    assert!(app.window().entries.iter().any(|e| e.name() == "otro.txt"));
    assert!(app.window().entries.iter().all(|e| e.section.is_none()));
    Ok(())
}

#[test]
fn a_stopped_search_says_so_and_keeps_what_it_found() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("stopped");
    let dir = searchable(&temp);
    let mut app = started(&temp, &dir);
    run_search(&mut app, "informe");
    click(&mut app, card::stop_key());
    app.pump(Instant::now());
    let status = app.window().search_status;
    assert_eq!(status.end, SearchEnd::Stopped);
    let text = card::context(&app.window().location, 0, status, false).ok_or("a header")?;
    assert!(text.text.contains("búsqueda detenida"), "{}", text.text);
    assert_eq!(
        app.window().location,
        Location::Search {
            query: "informe".to_owned()
        }
    );
    Ok(())
}

#[test]
fn emptying_the_field_ends_the_search_and_a_late_answer_is_dropped() {
    let temp = scratch("ended");
    let dir = searchable(&temp);
    let mut app = started(&temp, &dir);
    run_search(&mut app, "informe");
    // The field is emptied before the walk answers.
    let now = Instant::now();
    app.window_mut().search_edited(String::new(), now);
    app.handle(&UiEvent::Escape, now);
    assert_eq!(app.window().location, Location::Folder(dir));
    app.pump(now);
    assert_eq!(app.window().location, Location::Folder(temp.0.join("raiz")));
    assert!(app.window().entries.iter().all(|e| e.section.is_none()));
}

/// A `recently-used.xbel` under `data` naming `files` with their `visited`
/// stamps, as the desktop writes one.
fn write_xbel(data: &Path, files: &[(&Path, &str)]) {
    assert!(fs::create_dir_all(data).is_ok());
    let mut xbel = String::from("<?xml version=\"1.0\"?>\n<xbel version=\"1.0\">\n");
    for (path, visited) in files {
        let uri = celestina_core::file_uri::from_path(path).unwrap_or_default();
        xbel.push_str(&format!(
            "<bookmark href=\"{uri}\" added=\"{visited}\" modified=\"{visited}\" visited=\"{visited}\"/>\n"
        ));
    }
    xbel.push_str("</xbel>\n");
    assert!(fs::write(data.join("recently-used.xbel"), xbel).is_ok());
}

fn recent_row(app: &Siderita) -> Result<celestina_app::Key, Box<dyn std::error::Error>> {
    let at = app
        .window()
        .side
        .places
        .iter()
        .position(|row| row.target == Location::Recent)
        .ok_or("a Recientes row")?;
    Ok(side::row_key(Section::Places, at))
}

#[test]
fn recent_lists_the_recent_files() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("recent");
    let dir = temp.0.join("docs");
    assert!(fs::create_dir_all(&dir).is_ok());
    for name in ["viejo.txt", "nuevo.txt"] {
        assert!(fs::write(dir.join(name), b"contenido").is_ok());
    }
    // The list names a file that is gone: it is not shown.
    let data = temp.0.join("data");
    write_xbel(
        &data,
        &[
            (&dir.join("viejo.txt"), "2026-07-01T10:00:00Z"),
            (&dir.join("nuevo.txt"), "2026-07-21T18:04:09Z"),
            (&dir.join("borrado.txt"), "2026-07-20T09:00:00Z"),
        ],
    );
    let mut app = started(&temp, &dir);
    app.set_recent_source(Arc::new(move || crate::recent::load_from(&data, 100)));
    let now = Instant::now();

    let row = recent_row(&app)?;
    click(&mut app, row);
    assert_eq!(app.window().location, Location::Recent);
    app.pump(now);

    // Newest first, existing files only; the subtitle is the folder.
    let listed = app.window().listed();
    let names: Vec<_> = listed.iter().map(|e| e.name()).collect();
    assert_eq!(names, ["nuevo.txt", "viejo.txt"]);
    assert_eq!(
        listed[0].subtitle.as_deref(),
        Some(dir.to_string_lossy().as_ref())
    );
    assert!(listed[0].modified.is_some());
    assert_eq!(listed[0].size, 9);

    // Back returns to the folder.
    click(&mut app, card::back_key());
    assert_eq!(app.window().location, Location::Folder(dir));
    Ok(())
}
