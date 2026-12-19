//! `FileManager1` through a private peer: each request shape becomes one
//! message for the window, and the window opens and selects.

use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{
    folders_of, parent_folder, FileManager1, Target, FILE_MANAGER_NAME, FILE_MANAGER_PATH,
};
use crate::{app::Message, app::Siderita, fakes, window::Location};

/// A `FileManager1` served on a private pair, and the messages it posts.
fn served() -> Result<
    (
        zbus::blocking::Connection,
        zbus::blocking::Connection,
        Receiver<Message>,
    ),
    Box<dyn std::error::Error>,
> {
    let (post, messages) = mpsc::channel::<Message>();
    let (client, server) = fakes::peers(move |builder| {
        builder.serve_at(
            FILE_MANAGER_PATH,
            FileManager1::new(Box::new(move |message| post.send(message).is_ok())),
        )
    })?;
    Ok((client, server, messages))
}

fn call(
    client: &zbus::blocking::Connection,
    method: &str,
    uris: Vec<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let proxy = zbus::blocking::Proxy::new(
        client,
        FILE_MANAGER_NAME,
        FILE_MANAGER_PATH,
        "org.freedesktop.FileManager1",
    )?;
    proxy.call::<_, _, ()>(method, &(uris, "startup"))?;
    Ok(())
}

fn uri(path: &std::path::Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(celestina_core::file_uri::from_path(path)
        .ok_or("a uri")?
        .to_string())
}

#[test]
fn filemanager1_show_items_opens_and_selects() -> Result<(), Box<dyn std::error::Error>> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("siderita-fm1-{}-{nanos}", std::process::id()));
    assert!(fs::create_dir_all(&dir).is_ok());
    let wanted = dir.join("buscado.txt");
    assert!(fs::write(&wanted, b"x").is_ok());
    assert!(fs::write(dir.join("otro.txt"), b"x").is_ok());

    let (client, _server, messages) = served()?;
    call(&client, "ShowItems", vec![uri(&wanted)?])?;
    let Ok(Message::Show { folders, select }) = messages.recv_timeout(Duration::from_secs(5))
    else {
        return Err("ShowItems posted no Show".into());
    };
    assert_eq!(folders, std::slice::from_ref(&dir));
    assert_eq!(select, std::slice::from_ref(&wanted));

    // The window opens the folder in a tab of its own, in front, with the
    // item selected once it is read.
    let now = Instant::now();
    let mut app = Siderita::detached(PathBuf::from("/"));
    app.start(now);
    app.pump(now);
    app.show(folders, select, now);
    app.pump(now);
    assert_eq!(app.window().tabs.len(), 2);
    assert_eq!(app.window().location, Location::Folder(dir.clone()));
    assert_eq!(app.window().selected.iter().collect::<Vec<_>>(), [&wanted]);

    // A folder request lists no selection.
    call(&client, "ShowFolders", vec![uri(&dir)?])?;
    let Ok(Message::Show { folders, select }) = messages.recv_timeout(Duration::from_secs(5))
    else {
        return Err("ShowFolders posted no Show".into());
    };
    assert_eq!((folders, select), (vec![dir.clone()], Vec::new()));

    // A request that names no local folder posts a `Show` with no folders:
    // a process the bus started for it leaves on that.
    call(
        &client,
        "ShowFolders",
        vec!["smb://host/x".to_owned(), "file:///tmp?x=1".to_owned()],
    )?;
    call(&client, "ShowItemProperties", vec![uri(&wanted)?])?;
    assert!(matches!(
        messages.recv_timeout(Duration::from_secs(5)),
        Ok(Message::Show { folders, .. }) if folders.is_empty()
    ));
    assert!(matches!(
        messages.recv_timeout(Duration::from_secs(5)),
        Ok(Message::Show { folders, .. }) if !folders.is_empty()
    ));
    assert!(messages.try_recv().is_err());
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// A request naming no local folder must be told apart, so nothing opens on
/// another host's path of the same name.
#[test]
fn a_request_naming_no_local_folder_resolves_to_none() {
    let uris = |list: &[&str]| list.iter().map(|u| (*u).to_owned()).collect::<Vec<_>>();
    assert!(folders_of(&uris(&["smb://host/x"]), Target::Folders).is_empty());
    assert!(folders_of(&uris(&["file:///home/toni?x=1"]), Target::Folders).is_empty());
    assert!(folders_of(&uris(&["file:///"]), Target::Items).is_empty());
    assert_eq!(
        folders_of(&uris(&["smb://host/x", "file:///tmp"]), Target::Folders),
        vec![PathBuf::from("/tmp")]
    );
    // Two items of one folder name it once.
    assert_eq!(
        folders_of(&uris(&["file:///tmp/a", "file:///tmp/b"]), Target::Items),
        vec![PathBuf::from("/tmp")]
    );
}

#[test]
fn parent_folder_of_an_item_uri() {
    assert_eq!(
        parent_folder("file:///home/toni/nota.txt"),
        Some(PathBuf::from("/home/toni"))
    );
    assert_eq!(parent_folder("file://otherhost/etc/passwd"), None);
    assert_eq!(parent_folder("file:///home/toni/nota.txt#x"), None);
    assert_eq!(
        parent_folder("file://localhost/home/toni/nota.txt"),
        Some(PathBuf::from("/home/toni"))
    );
}
