// language-contract: allow-non-english
// The tests read the Spanish menu rows and notices the person reads.

//! Archives through the app: extract, compress, the password question and the
//! menu that follows the sniff, on temporary folders with inline workers.

use std::{fs, io::Write, path::PathBuf};

use celestina_core::CancellationToken;
use siderita_archive::{Format, Utc};

use super::tests::{notices, read, scratch, settle, started, write, Temp};
use crate::{
    actions::{Request, WriteOp},
    app::Siderita,
    dialogs::{ArchiveFormat, Confirmed, Dialog},
    window::views,
};

/// A zip with `carpeta/uno.txt` made by the archive domain itself, in `into`.
fn zipped(temp: &Temp, into: &str) -> PathBuf {
    let tree = temp.dir.join("tree");
    assert!(fs::create_dir_all(tree.join("carpeta")).is_ok());
    write(&tree.join("carpeta/uno.txt"), "uno");
    let archive = temp.dir.join(into).join("datos.zip");
    let made = siderita_archive::create(
        &[tree.join("carpeta")],
        &archive,
        Format::Zip,
        &Utc,
        &CancellationToken::new(),
        &mut |_| {},
    );
    assert!(made.is_ok(), "{made:?}");
    archive
}

fn extract(app: &mut Siderita, sources: Vec<PathBuf>) {
    let into = app.window().folder_on_screen();
    app.pending.push(Request::Write(WriteOp::Extract {
        sources,
        into: into.unwrap_or_default(),
    }));
    app.perform();
}

#[test]
fn extract_round_trips_a_zip() {
    let temp = scratch("unzip");
    let archive = zipped(&temp, "src");
    let (mut app, now) = started(&temp);
    extract(&mut app, vec![archive]);
    assert!(!app.window().jobs.is_empty(), "the job shows while it runs");
    settle(&mut app, now);
    assert_eq!(read(&temp.dir.join("dest/carpeta/uno.txt")), "uno");
    assert!(app.window().jobs.is_empty());
    assert!(notices(&mut app).is_empty(), "no failure to report");
}

#[test]
fn compress_then_extract_targz() {
    let temp = scratch("targz");
    let source = temp.dir.join("src/carpeta");
    assert!(fs::create_dir_all(&source).is_ok());
    write(&source.join("nota.txt"), "hola");
    let (mut app, now) = started(&temp);
    app.confirmed.push(Confirmed::Compress {
        sources: vec![source],
        into: temp.dir.join("dest"),
        name: "nota.tar.gz".to_owned(),
        format: ArchiveFormat::TarGz,
    });
    app.perform();
    settle(&mut app, now);
    let archive = temp.dir.join("dest/nota.tar.gz");
    assert_eq!(siderita_archive::sniff(&archive), Some(Format::TarGz));
    assert!(fs::create_dir_all(temp.dir.join("out")).is_ok());
    app.pending.push(Request::Write(WriteOp::Extract {
        sources: vec![archive],
        into: temp.dir.join("out"),
    }));
    app.perform();
    settle(&mut app, now);
    assert_eq!(read(&temp.dir.join("out/carpeta/nota.txt")), "hola");
}

#[test]
fn wrong_password_keeps_the_dialog() {
    let temp = scratch("secret");
    let archive = temp.dir.join("src/cerrado.zip");
    let file = fs::File::create(&archive);
    assert!(file.is_ok());
    if let Ok(file) = file {
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .with_aes_encryption(zip::AesMode::Aes256, "clave 1");
        assert!(writer.start_file("carpeta/dentro.txt", options).is_ok());
        assert!(writer.write_all(b"secreto").is_ok());
        assert!(writer.finish().is_ok());
    }
    let (mut app, now) = started(&temp);
    extract(&mut app, vec![archive.clone()]);
    settle(&mut app, now);
    assert!(
        matches!(app.dialog(), Some(Dialog::Password(d)) if !d.is_wrong()),
        "an encrypted archive asks"
    );
    assert!(!app.window().jobs.is_empty(), "the parked job stays listed");

    app.answer_password(Some(b"mala".to_vec()));
    settle(&mut app, now);
    assert!(
        matches!(app.dialog(), Some(Dialog::Password(d)) if d.is_wrong()),
        "a wrong password keeps the dialog and says so"
    );
    assert!(!temp.dir.join("dest/carpeta/dentro.txt").exists());

    app.answer_password(Some(b"clave 1".to_vec()));
    settle(&mut app, now);
    assert!(app.dialog().is_none(), "the archive opened");
    assert_eq!(read(&temp.dir.join("dest/carpeta/dentro.txt")), "secreto");
    assert!(app.window().jobs.is_empty());
}

#[test]
fn skipping_a_password_goes_on_and_reports_it() {
    let temp = scratch("skip");
    let archive = temp.dir.join("src/cerrado.zip");
    let file = fs::File::create(&archive);
    if let Ok(file) = file {
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .with_aes_encryption(zip::AesMode::Aes256, "clave 1");
        assert!(writer.start_file("carpeta/dentro.txt", options).is_ok());
        assert!(writer.write_all(b"secreto").is_ok());
        assert!(writer.finish().is_ok());
    }
    let (mut app, now) = started(&temp);
    extract(&mut app, vec![archive]);
    settle(&mut app, now);
    app.dialog_dismissed();
    app.perform();
    settle(&mut app, now);
    assert!(app.dialog().is_none());
    let said = notices(&mut app);
    assert!(
        said.iter().any(|n| n.contains("hace falta la contraseña")),
        "{said:?}"
    );
    assert!(app.window().jobs.is_empty());
}

/// An archive with one AES-encrypted member `<stem>/<stem>.txt` under `password`.
fn locked(temp: &Temp, stem: &str, password: &str) -> PathBuf {
    let archive = temp.dir.join("src").join(format!("{stem}.zip"));
    let file = fs::File::create(&archive);
    assert!(file.is_ok());
    if let Ok(file) = file {
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .with_aes_encryption(zip::AesMode::Aes256, password);
        assert!(writer
            .start_file(format!("{stem}/{stem}.txt"), options)
            .is_ok());
        assert!(writer.write_all(stem.as_bytes()).is_ok());
        assert!(writer.finish().is_ok());
    }
    archive
}

#[test]
fn several_archives_with_one_password_ask_once() {
    let temp = scratch("several-same");
    let plain = zipped(&temp, "src");
    let sources = vec![
        locked(&temp, "uno", "clave 1"),
        plain,
        locked(&temp, "dos", "clave 1"),
        locked(&temp, "tres", "clave 1"),
    ];
    let (mut app, now) = started(&temp);
    extract(&mut app, sources);
    settle(&mut app, now);
    assert!(
        matches!(app.dialog(), Some(Dialog::Password(d)) if !d.is_wrong()),
        "the first locked archive asks"
    );
    app.answer_password(Some(b"clave 1".to_vec()));
    settle(&mut app, now);
    assert!(
        app.dialog().is_none(),
        "the one answer opened every archive"
    );
    for stem in ["uno", "dos", "tres"] {
        assert_eq!(
            read(&temp.dir.join(format!("dest/{stem}/{stem}.txt"))),
            stem
        );
    }
    assert_eq!(read(&temp.dir.join("dest/carpeta/uno.txt")), "uno");
    assert!(notices(&mut app).is_empty(), "nothing failed");
    assert!(app.window().jobs.is_empty());
}

#[test]
fn an_archive_with_another_password_asks_again_and_the_rest_goes_on() {
    let temp = scratch("several-mixed");
    let sources = vec![
        locked(&temp, "uno", "clave 1"),
        locked(&temp, "tres", "clave 1"),
        locked(&temp, "dos", "otra"),
    ];
    let (mut app, now) = started(&temp);
    extract(&mut app, sources);
    settle(&mut app, now);
    app.answer_password(Some(b"clave 1".to_vec()));
    settle(&mut app, now);
    assert!(
        matches!(app.dialog(), Some(Dialog::Password(d)) if !d.is_wrong()),
        "the archive the password does not open asks for its own, not as a retry"
    );
    assert_eq!(read(&temp.dir.join("dest/uno/uno.txt")), "uno");
    assert_eq!(read(&temp.dir.join("dest/tres/tres.txt")), "tres");
    assert!(!temp.dir.join("dest/dos/dos.txt").exists());
    app.answer_password(Some(b"mala".to_vec()));
    settle(&mut app, now);
    assert!(
        matches!(app.dialog(), Some(Dialog::Password(d)) if d.is_wrong()),
        "a wrong answer for this archive says so"
    );
    app.answer_password(Some(b"otra".to_vec()));
    settle(&mut app, now);
    assert!(app.dialog().is_none());
    for stem in ["uno", "dos", "tres"] {
        assert_eq!(
            read(&temp.dir.join(format!("dest/{stem}/{stem}.txt"))),
            stem
        );
    }
    assert!(app.window().jobs.is_empty());
}

#[test]
fn extract_menu_follows_the_sniff() {
    let temp = scratch("menu");
    let archive = zipped(&temp, "dest");
    let text = temp.dir.join("dest/nota.txt");
    write(&text, "x");
    let (mut app, _) = started(&temp);
    assert!(app.context(views::entry_key(&archive)));
    let items = app.take_effects().menu.map(|(_, i)| i).unwrap_or_default();
    assert!(
        items.iter().any(|i| i.label == "Extraer aquí"),
        "a zip extracts"
    );
    assert!(app.context(views::entry_key(&text)));
    let items = app.take_effects().menu.map(|(_, i)| i).unwrap_or_default();
    assert!(!items.iter().any(|i| i.label.starts_with("Extraer")));
}
