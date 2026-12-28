// language-contract: allow-non-english
// The tests read the Spanish notices and volume names the person reads.

//! The devices through the app, against stand-in UDisks2 and Magnetita on
//! private channels: volumes in the side panel, mount on click, the eject
//! button, rename and format, and the phone rows.

use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use celestina_app::{
    controls::testing::laid_out, ControlSurface, Key, SurfaceLook, UiEvent, View, ViewCx,
};
use celestina_paint::Theme;
use celestina_ui::Tree;

use crate::{
    actions::{DialogOp, Request},
    app::Siderita,
    dialogs::{Confirmed, Dialog, FsKind},
    fakes::{self, Disk},
    ops::disk::Bus,
    volumes,
    window::{
        side::{self, Section, SideData},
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
        "siderita-devices-{label}-{}-{nanos}",
        std::process::id()
    ));
    assert!(fs::create_dir_all(&dir).is_ok());
    Temp(dir)
}

/// A started window on `temp`, its disk work going to `client`.
fn started(temp: &Temp, client: Option<&zbus::blocking::Connection>) -> Siderita {
    let now = Instant::now();
    let mut app = Siderita::detached(temp.0.clone());
    app.start(now);
    app.pump(now);
    app.window_mut().side = SideData::catalogue(&temp.0);
    if let Some(client) = client {
        let client = client.clone();
        let bus: Bus = Arc::new(move || Ok(client.clone()));
        app.set_disk_bus(bus);
    }
    let _ = app.take_effects();
    app
}

fn notices(app: &mut Siderita) -> Vec<String> {
    app.take_effects()
        .notices
        .into_iter()
        .map(|n| n.text)
        .collect()
}

fn has_key(app: &Siderita, key: Key) -> bool {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (1120.0, 720.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view: View =
        ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
            app.window().view(cx)
        });
    laid_out(view, (1120.0, 720.0)).node_by_key(key).is_some()
}

fn unmounted_usb(temp: &Temp) -> Disk {
    Disk {
        mount_at: temp.0.join("usb").to_string_lossy().into_owned(),
        ..Disk::usb("sdb1", "FOTOS")
    }
}

#[test]
fn mount_on_click_then_open() -> Result<(), Box<dyn std::error::Error>> {
    let _slot = fakes::one_disk_at_a_time();
    let temp = scratch("mount");
    assert!(fs::create_dir_all(temp.0.join("usb")).is_ok());
    let (client, _server, calls) = fakes::udisks(&[unmounted_usb(&temp)])?;
    let mut app = started(&temp, Some(&client));
    app.volumes_listed(volumes::list_volumes(&client));
    assert_eq!(app.window().side.volumes.len(), 1);
    assert!(!app.window().side.volumes[0].mounted);
    assert_eq!(app.window().side.volumes[0].row.label, "FOTOS");

    let now = Instant::now();
    app.handle(&UiEvent::Click(side::row_key(Section::Devices, 0)), now);
    assert_eq!(notices(&mut app), ["Montando…"]);
    app.pump(now);
    assert_eq!(*calls.lock().map_err(|_| "calls")?, ["Mount sdb1"]);
    assert_eq!(
        app.window().location,
        Location::Folder(temp.0.join("usb")),
        "mounted, then its mount point is open"
    );
    Ok(())
}

#[test]
fn unmount_offers_only_for_removable() -> Result<(), Box<dyn std::error::Error>> {
    let _slot = fakes::one_disk_at_a_time();
    let temp = scratch("unmount");
    let mounted = Disk {
        mount: Some("/run/media/test/MOVIL".to_owned()),
        ..Disk::usb("sdc1", "MOVIL")
    };
    let internal = Disk {
        removable: false,
        ..Disk::usb("nvme0n1p2", "DATOS")
    };
    let system = Disk {
        hint_system: true,
        ..Disk::usb("sdd1", "SISTEMA")
    };
    let (client, _server, calls) =
        fakes::udisks(&[unmounted_usb(&temp), mounted, internal, system])?;
    // Only removable, non-system filesystems are listed, by name.
    let listed = volumes::list_volumes(&client)?;
    let names: Vec<_> = listed.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["FOTOS", "MOVIL"]);

    let mut app = started(&temp, Some(&client));
    app.volumes_listed(Ok(listed));
    let rows = &app.window().side.volumes;
    assert_eq!((rows[0].mounted, rows[1].mounted), (false, true));
    // The eject button is drawn on the mounted row only.
    assert!(!has_key(&app, side::eject_key(0)));
    assert!(has_key(&app, side::eject_key(1)));

    let now = Instant::now();
    app.handle(&UiEvent::Click(side::eject_key(1)), now);
    app.pump(now);
    assert_eq!(*calls.lock().map_err(|_| "calls")?, ["Unmount sdc1"]);
    assert!(notices(&mut app).contains(&"Disco desmontado".to_owned()));
    Ok(())
}

#[test]
fn rename_and_format_go_through_udisks() -> Result<(), Box<dyn std::error::Error>> {
    let _slot = fakes::one_disk_at_a_time();
    let temp = scratch("disk");
    let (client, _server, calls) = fakes::udisks(&[unmounted_usb(&temp)])?;
    let mut app = started(&temp, Some(&client));
    app.volumes_listed(volumes::list_volumes(&client));
    let now = Instant::now();

    // «Cambiar nombre»: the row becomes a field; Enter renames through UDisks2,
    // FAT labels in capitals.
    app.pending.push(Request::Dialog(DialogOp::RenameVolume(
        "/dev/sdb1".to_owned(),
    )));
    app.perform();
    assert_eq!(
        app.window().renaming,
        Some(crate::window::Renaming::Volume(0))
    );
    app.rename_typed("datos");
    app.pump(now);
    assert_eq!(*calls.lock().map_err(|_| "calls")?, ["SetLabel sdb1 DATOS"]);

    // «Formatear…»: the dialog opens on the facts of the volume, and its
    // confirmation formats it.
    app.pending
        .push(Request::Dialog(DialogOp::Format("/dev/sdb1".to_owned())));
    app.open_dialogs();
    assert!(matches!(app.dialog, Some(Dialog::Format(_))));
    app.dialog = None;
    app.confirmed.push(Confirmed::Format {
        device: "/dev/sdb1".to_owned(),
        fs: FsKind::ExFat,
        label: "Fotos".to_owned(),
        quick: true,
        whole_disk: false,
    });
    app.perform();
    app.pump(now);
    assert_eq!(
        *calls.lock().map_err(|_| "calls")?,
        ["SetLabel sdb1 DATOS", "Format exfat Fotos"]
    );
    Ok(())
}

#[test]
fn a_volume_named_by_a_stale_device_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    let _slot = fakes::one_disk_at_a_time();
    let temp = scratch("stale");
    let (client, _server, calls) = fakes::udisks(&[unmounted_usb(&temp)])?;
    let mut app = started(&temp, Some(&client));
    app.volumes_listed(volumes::list_volumes(&client));
    app.rename_volume("/dev/sdz9", "X");
    app.pump(Instant::now());
    assert!(calls.lock().map_err(|_| "calls")?.is_empty());
    assert_eq!(notices(&mut app), ["El dispositivo ya no está conectado"]);
    Ok(())
}

#[test]
fn phone_rows_follow_devices1() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("phones");
    let mount = temp.0.join("galaxy");
    assert!(fs::create_dir_all(&mount).is_ok());
    let (client, _server, calls) = fakes::magnetita(&[
        fakes::Phone {
            id: "aa11",
            name: "Galaxy",
            connected: true,
            mount: mount.to_string_lossy().into_owned(),
        },
        fakes::Phone {
            id: "bb22",
            name: "Pixel",
            connected: false,
            mount: String::new(),
        },
    ])?;
    let mut app = started(&temp, None);
    app.phones_listed(crate::devices::list_devices(&client));
    let phones = &app.window().side.phones;
    let seen: Vec<_> = phones
        .iter()
        .map(|p| (p.label.as_str(), p.connected, p.mount.is_some()))
        .collect();
    assert_eq!(seen, [("Galaxy", true, true), ("Pixel", false, false)]);
    assert!(has_key(&app, side::row_key(Section::Phone, 1)));

    // A mounted phone opens its mount; an offline one opens nothing; the tab
    // is named by the phone, not by its stable id.
    let now = Instant::now();
    app.open_phone(1);
    app.pump(now);
    assert_ne!(app.window().location, Location::Folder(mount.clone()));
    // A middle click on a mounted phone opens its tab behind; on an offline
    // one, nothing, as the left click.
    app.handle(&UiEvent::MiddleClick(side::row_key(Section::Phone, 1)), now);
    assert_eq!(app.window().tab_count(), 1);
    app.handle(&UiEvent::MiddleClick(side::row_key(Section::Phone, 0)), now);
    app.pump(now);
    assert_eq!(app.window().tab_count(), 2);
    assert_eq!(app.window().active_tab, 0, "the tab opens behind");

    app.handle(&UiEvent::Click(side::row_key(Section::Phone, 0)), now);
    app.pump(now);
    assert_eq!(app.window().location, Location::Folder(mount));
    assert_eq!(app.window().title(), "Galaxy");

    // The actions reach Magnetita over the contract.
    crate::devices::ring(&client, "aa11");
    crate::devices::media_action(&client, "aa11", "Next");
    assert_eq!(
        *calls.lock().map_err(|_| "calls")?,
        ["Ring aa11", "MediaAction aa11 Next"]
    );
    Ok(())
}
