//! The dialogs through the app: which pending requests open one, that a
//! purge only asks, what a confirmed dialog queues, and that a password
//! stays asked until the archive opens.

use std::{
    fs,
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use crate::{
    actions::{DialogOp, Request, WriteOp},
    app::Siderita,
    dialogs::{cancel_key, confirm_key, Answer, Confirmed, Dialog},
};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn started() -> (Siderita, Temp) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("siderita-dlg-{}-{nanos}", std::process::id()));
    assert!(fs::create_dir_all(&dir).is_ok());
    assert!(fs::write(dir.join("a.txt"), b"x").is_ok());
    let temp = Temp(dir.clone());
    let now = Instant::now();
    let mut app = Siderita::detached(dir);
    app.start(now);
    app.pump(now);
    let _ = app.take_effects();
    (app, temp)
}

#[test]
fn a_new_folder_request_opens_its_dialog_and_holds_nothing_back() {
    let (mut app, temp) = started();
    app.pending
        .push(Request::Write(WriteOp::NewFolder(temp.0.clone())));
    app.pending
        .push(Request::Write(WriteOp::Trash(vec![temp.0.join("a.txt")])));
    app.open_dialogs();
    assert!(matches!(app.dialog(), Some(Dialog::Name(_))));
    assert!(
        app.take_effects().focus.is_some(),
        "the field takes the focus"
    );
    let left = app.take_pending();
    assert_eq!(left.len(), 1, "the trash waits for the operations");
    assert!(matches!(left[0], Request::Write(WriteOp::Trash(_))));
    // The names of the folder are what the dialog judges a clash by.
    if let Some(Dialog::Name(d)) = app.dialog_mut() {
        d.set_text("a.txt");
        assert!(!d.can_create());
        d.set_text("b");
    }
    let answer = app.dialog_mut().map(|d| d.press(confirm_key()));
    assert!(matches!(
        answer,
        Some(Answer::Confirm(Confirmed::NewFolder { .. }))
    ));
    if let Some(answer) = answer {
        app.dialog_answered(answer);
    }
    assert!(app.dialog().is_none());
    assert_eq!(app.take_confirmed().len(), 1);
}

#[test]
fn purge_asks_first() {
    let (mut app, temp) = started();
    let doomed = temp.0.join("a.txt");
    app.pending
        .push(Request::Write(WriteOp::Purge(vec![doomed.clone()])));
    app.open_dialogs();
    assert!(matches!(app.dialog(), Some(Dialog::Purge(_))));
    assert!(
        app.take_pending().is_empty(),
        "the purge is not queued to be written"
    );
    assert!(app.take_confirmed().is_empty());
    app.dialog_dismissed();
    assert!(app.dialog().is_none());
    assert!(app.take_confirmed().is_empty(), "Escape confirms nothing");
    app.pending
        .push(Request::Write(WriteOp::Purge(vec![doomed.clone()])));
    app.open_dialogs();
    let answer = app.dialog_mut().map(|d| d.press(confirm_key()));
    if let Some(answer) = answer {
        app.dialog_answered(answer);
    }
    assert_eq!(app.take_confirmed(), vec![Confirmed::Purge(vec![doomed])]);
}

#[test]
fn only_one_dialog_is_open_and_the_next_request_waits() {
    let (mut app, temp) = started();
    app.pending
        .push(Request::Dialog(DialogOp::Compress(vec![temp
            .0
            .join("a.txt")])));
    app.pending
        .push(Request::Write(WriteOp::NewFile(temp.0.clone())));
    app.open_dialogs();
    assert!(matches!(app.dialog(), Some(Dialog::Compress(_))));
    assert_eq!(app.take_pending().len(), 1);
    app.pending
        .push(Request::Write(WriteOp::NewFile(temp.0.clone())));
    app.open_dialogs();
    assert!(
        matches!(app.dialog(), Some(Dialog::Compress(_))),
        "still the first"
    );
    assert_eq!(app.take_pending().len(), 1);
    if let Some(d) = app.dialog_mut() {
        assert_eq!(d.press(cancel_key()), Answer::Close);
    }
}

#[test]
fn a_password_stays_asked_until_the_archive_opens() {
    let (mut app, _temp) = started();
    app.ask_password(PathBuf::from("/d/x.zip"));
    app.dialog_answered(Answer::Confirm(Confirmed::Password {
        archive: PathBuf::from("/d/x.zip"),
    }));
    assert!(
        matches!(app.dialog(), Some(Dialog::Password(_))),
        "wrong password: still open"
    );
    if let Some(Dialog::Password(d)) = app.dialog_mut() {
        d.wrong();
        assert!(d.is_wrong());
    }
    assert_eq!(app.take_confirmed().len(), 1);
    app.dialog_dismissed();
    assert!(app.dialog().is_none(), "Escape skips the archive");
    let skipped = app.take_confirmed();
    assert!(matches!(skipped[..], [Confirmed::PasswordSkipped { .. }]));
}

#[test]
fn a_conflict_is_asked_one_at_a_time() {
    let (mut app, _temp) = started();
    app.ask_conflict("a.txt", 2);
    assert!(matches!(app.dialog(), Some(Dialog::Conflict(_))));
    app.dialog_dismissed();
    let got = app.take_confirmed();
    assert!(matches!(
        got[..],
        [Confirmed::Conflict {
            resolution: crate::dialogs::Resolution::Cancel,
            all: false
        }]
    ));
    assert!(app.dialog().is_none());
}
