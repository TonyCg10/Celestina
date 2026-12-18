//! The editing session as a state machine: what a host is told to do, and what
//! it is protected from. Driven without a worker — the jobs are run inline —
//! because the point of splitting the session out was that it can be.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use celestina_core::{CancellationToken, Generation, GenerationClock};
use grafita_core::open::{open, open_with, probe, Limits, OpenRefusal};
use grafita_core::recent::{self, RecentChange};
use grafita_core::save::perform;
use grafita_core::session::{DeclineReason, DocumentSession, Edit, Event, Failure};
use grafita_core::worker::{Completion, DocumentWorker, Job};
use grafita_core::{Encoding, SingleByte};
use grafita_core::{Position, PositionError, Span};

static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(1);

fn scratch(label: &str) -> PathBuf {
    let sequence = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "grafita-session-{label}-{}-{sequence}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("scratch directory");
    path
}

/// A session that keeps no recent-documents list, so a test never writes the
/// history of whoever runs it.
fn new_session() -> DocumentSession {
    DocumentSession::new(Limits::default()).with_recent_store(None)
}

/// Runs a session's job inline, the way a worker would, and hands the
/// answer back. No threads: the session is a state machine and the point of
/// the split is that it can be tested as one.
fn pump(session: &mut DocumentSession, job: Job) -> Option<Event> {
    let outcome = session.receive(complete(job));
    let event = outcome.event;
    match outcome.job {
        // An answer can carry both an event and follow-up work (an open that
        // must also be remembered); the event is the one a host acts on.
        Some(next) => pump(session, next).or(event),
        None => event,
    }
}

/// What the worker would answer for `job`.
fn complete(job: Job) -> Completion {
    let cancellation = CancellationToken::new();
    match job {
        Job::Probe {
            path,
            generation,
            limits,
        }
        | Job::Classify {
            path,
            generation,
            limits,
        } => Completion::Probed {
            generation,
            result: Box::new(probe(&path, generation, limits, &cancellation)),
        },
        Job::Open {
            path,
            generation,
            limits,
        } => Completion::Opened {
            generation,
            result: Box::new(open(&path, generation, limits, &cancellation)),
        },
        Job::OpenWith {
            path,
            encoding,
            generation,
            limits,
        } => Completion::Opened {
            generation,
            result: Box::new(open_with(
                &path,
                encoding,
                generation,
                limits,
                &cancellation,
            )),
        },
        Job::SaveAs {
            path,
            bytes,
            generation,
            revision,
        } => Completion::Created {
            generation,
            revision,
            result: Box::new(grafita_core::save::create(&path, &bytes)),
        },
        Job::Save {
            request,
            generation,
        } => Completion::Saved {
            generation,
            revision: request.revision(),
            result: Box::new(perform(&request, &cancellation)),
        },
        Job::RecentChange { store, change } => {
            recent::change(&store, &change);
            Completion::RecentChanged
        }
        Job::RecentList { store } => Completion::RecentListed {
            paths: recent::list(&store, &cancellation),
        },
    }
}

fn open_session(path: &std::path::Path) -> (DocumentSession, Option<Event>) {
    let mut session = new_session();
    let outcome = session.open(path);
    let job = outcome.job.expect("a probe job");
    let event = pump(&mut session, job);
    (session, event)
}

#[test]
fn a_text_file_opens_and_hands_its_projection_to_the_widget() {
    let root = scratch("session-open");
    let path = root.join("notas.txt");
    fs::write(&path, b"uno\r\ndos\r\n").expect("write");

    let (session, event) = open_session(&path);

    assert_eq!(
        event,
        Some(Event::PushText {
            text: "uno\ndos\n".to_owned(),
            caret: 0
        })
    );
    assert!(session.state().active);
    assert!(!session.state().dirty);
    assert!(!session.state().busy);
    assert_eq!(session.state().name, "notas.txt");

    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_binary_file_is_declined_by_content_and_opens_nothing() {
    let root = scratch("session-binary");
    let path = root.join("programa");
    fs::write(&path, b"\x7fELF\x02\x01\x01\x00\x00\x00").expect("write");

    let (session, event) = open_session(&path);

    assert!(matches!(
        event,
        Some(Event::Declined {
            reason: DeclineReason::NotText,
            ..
        })
    ));
    assert!(!session.state().active);
    assert!(!session.state().busy);
    assert!(matches!(
        session.state().failure,
        Some(Failure::Open(OpenRefusal::NotText { .. }))
    ));

    let _ = fs::remove_dir_all(root);
}

#[test]
fn typing_saving_and_closing_walk_the_whole_state_machine() {
    let root = scratch("session-cycle");
    let path = root.join("borrador.txt");
    fs::write(&path, b"uno\r\ndos\r\n").expect("write");

    let (mut session, _) = open_session(&path);

    // The widget reports its whole text, as a keystroke makes it do.
    let _ = session.apply_display_text("uno\ndos EDITADO\n");
    assert!(session.state().dirty);
    assert!(session.state().can_undo);

    // Closing over unsaved work asks rather than closing.
    let outcome = session.request_close();
    assert!(outcome.event.is_none());
    assert!(session.state().close_prompt);
    assert!(session.state().active);

    // Answering "save" writes and then closes.
    let outcome = session.save_and_close();
    let event = pump(&mut session, outcome.job.expect("a save job"));

    assert_eq!(event, Some(Event::Closed));
    assert!(!session.state().active);
    assert!(!session.state().close_prompt);
    assert_eq!(
        fs::read(&path).expect("read back"),
        b"uno\r\ndos EDITADO\r\n",
        "the terminators the file came with are what it keeps"
    );

    let _ = fs::remove_dir_all(root);
}

#[test]
fn undo_pushes_the_document_back_to_the_widget_and_redo_returns() {
    let root = scratch("session-undo");
    let path = root.join("historial.txt");
    fs::write(&path, b"base\n").expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.apply_display_text("base\nsegunda\n");

    // Undo puts the caret back where the edit began — offset 5, the start
    // of the second line — not at the top of the document.
    let outcome = session.undo();
    assert_eq!(
        outcome.event,
        Some(Event::PushText {
            text: "base\n".to_owned(),
            caret: 5
        })
    );
    assert!(!session.state().dirty);
    assert!(session.state().can_redo);

    let outcome = session.redo();
    assert!(matches!(outcome.event, Some(Event::PushText { .. })));
    assert!(session.state().dirty);

    // Handing the document its own projection back is not an edit.
    let text = session.display_text().to_owned();
    let outcome = session.apply_display_text(&text);
    assert!(outcome.event.is_none() && outcome.job.is_none());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_save_report_for_a_closed_document_is_dropped() {
    let root = scratch("session-stale");
    let path = root.join("cerrado.txt");
    fs::write(&path, b"contenido\n").expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.apply_display_text("contenido editado\n");
    let outcome = session.save();
    let job = outcome.job.expect("a save job");

    // The user closes before the worker answers.
    let _ = session.discard_and_close();
    assert!(!session.state().active);

    let event = pump(&mut session, job);
    assert_eq!(event, None, "a closed document takes no reports");
    assert!(!session.state().active);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_answer_older_than_the_newest_question_is_dropped() {
    let root = scratch("session-generation");
    let first = root.join("primero.txt");
    let second = root.join("segundo.txt");
    fs::write(&first, b"primero\n").expect("write");
    fs::write(&second, b"segundo\n").expect("write");

    let mut session = new_session();
    let stale = session.open(&first).job.expect("a probe job");
    let fresh = session.open(&second).job.expect("a probe job");

    // The stale answer arrives after the newer question was asked.
    assert_eq!(pump(&mut session, stale), None);
    assert!(!session.state().active);

    let _ = pump(&mut session, fresh);
    assert_eq!(session.state().name, "segundo.txt");

    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_search_selects_matches_in_order_and_wraps_both_ways() {
    let root = scratch("session-search");
    let path = root.join("buscar.txt");
    fs::write(&path, b"uno dos uno\ntres uno\n").expect("write");

    let (mut session, _) = open_session(&path);
    let outcome = session.set_search("uno", grafita_core::search::Query::default());

    assert_eq!(session.state().search_matches, 3);
    assert_eq!(session.state().search_index, Some(0));
    assert_eq!(outcome.event, Some(Event::Select { start: 0, end: 3 }));

    let outcome = session.find_next();
    assert_eq!(session.state().search_index, Some(1));
    assert_eq!(outcome.event, Some(Event::Select { start: 8, end: 11 }));

    // Past the last one it wraps back to the first.
    let _ = session.find_next();
    let outcome = session.find_next();
    assert_eq!(session.state().search_index, Some(0));
    assert_eq!(outcome.event, Some(Event::Select { start: 0, end: 3 }));

    // And backwards from the first wraps to the last.
    let outcome = session.find_previous();
    assert_eq!(session.state().search_index, Some(2));
    assert!(matches!(outcome.event, Some(Event::Select { .. })));

    let _ = fs::remove_dir_all(root);
}

#[test]
fn editing_the_document_keeps_the_match_count_honest() {
    let root = scratch("session-search-stale");
    let path = root.join("cambia.txt");
    fs::write(&path, b"gato gato\n").expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.set_search("gato", grafita_core::search::Query::default());
    assert_eq!(session.state().search_matches, 2);

    // A match list computed before an edit describes a document that no
    // longer exists, so it is recomputed rather than left to go stale.
    let _ = session.apply_display_text("gato\n");
    assert_eq!(session.state().search_matches, 1);

    let _ = session.apply_display_text("nada\n");
    assert_eq!(session.state().search_matches, 0);
    assert_eq!(session.state().search_index, None);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn replace_all_through_the_session_is_one_undo_and_clears_the_selection() {
    let root = scratch("session-replace-all");
    let path = root.join("reemplazo.txt");
    fs::write(&path, b"a x a x a\r\n").expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.set_search("x", grafita_core::search::Query::default());
    let outcome = session.replace_all("Y");

    assert_eq!(session.display_text(), "a Y a Y a\n");
    assert_eq!(session.state().search_matches, 0);
    assert!(matches!(outcome.event, Some(Event::PushText { .. })));

    // One undo, and the CRLF the file came with is still there.
    let _ = session.undo();
    assert_eq!(
        session.document().expect("document").text(),
        "a x a x a\r\n"
    );

    let _ = fs::remove_dir_all(root);
}

#[test]
fn replacing_one_match_at_a_time_walks_the_document_without_skipping() {
    let root = scratch("session-replace-one");
    let path = root.join("uno-a-uno.txt");
    fs::write(&path, b"n n n\n").expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.set_search("n", grafita_core::search::Query::default());

    // Removing a match shifts the rest down, so keeping the index is what
    // moves on. Three replacements must consume exactly three matches.
    for expected in [2, 1, 0] {
        let _ = session.replace_current("m");
        assert_eq!(session.state().search_matches, expected);
    }
    assert_eq!(session.display_text(), "m m m\n");

    let _ = fs::remove_dir_all(root);
}

#[test]
fn go_to_line_lands_on_the_line_start_and_clamps() {
    let root = scratch("session-goto");
    let path = root.join("lineas.txt");
    fs::write(&path, b"una\ndos\ntres\n").expect("write");

    let (mut session, _) = open_session(&path);

    assert_eq!(
        session.go_to_line(2).event,
        Some(Event::Select { start: 4, end: 4 })
    );
    // Past the end goes as far as the document allows.
    assert_eq!(
        session.go_to_line(9_999).event,
        Some(Event::Select { start: 13, end: 13 })
    );
    assert_eq!(session.line_count(), 4);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn generations_advance_with_every_question() {
    let mut clock = GenerationClock::default();
    assert_eq!(clock.current(), Generation::INITIAL);
    assert!(clock.issue().is_ok());
}

/// Activation asks whether a file is text without opening it: the question must
/// not disturb a document already open, and must answer for the file's bytes
/// rather than its name.
#[test]
fn classify_answers_without_opening_anything() {
    let root = scratch("classify");
    let text = root.join("cancion.mp3");
    let binary = root.join("documento.txt");
    // Both names lie about their content, which is the whole point.
    fs::write(&text, b"esto es texto\n").expect("write");
    fs::write(&binary, b"\x7fELF\x02\x01\x01\x00\x00\x00").expect("write");

    let mut session = new_session();

    for (path, editable) in [(&text, true), (&binary, false)] {
        let outcome = session.classify(path);
        let event = pump(&mut session, outcome.job.expect("a probe job"));
        match event {
            Some(Event::Classified {
                path: answered,
                editable: verdict,
            }) => {
                assert_eq!(&answered, path);
                assert_eq!(verdict, editable, "{}", path.display());
            }
            other => panic!("unexpected event for {}: {other:?}", path.display()),
        }
        assert!(!session.state().active, "classifying must open nothing");
        assert!(!session.state().busy, "and must not look busy afterwards");
    }

    let _ = fs::remove_dir_all(root);
}

/// A classification asked for while a document is open must leave that document
/// exactly where it was.
#[test]
fn classifying_does_not_disturb_an_open_document() {
    let root = scratch("classify-open");
    let open_me = root.join("abierto.txt");
    let other = root.join("otro.txt");
    fs::write(&open_me, b"contenido\n").expect("write");
    fs::write(&other, b"otra cosa\n").expect("write");

    let (mut session, _) = open_session(&open_me);
    let _ = session.apply_display_text("contenido editado\n");
    assert!(session.state().dirty);

    let outcome = session.classify(&other);
    let _ = pump(&mut session, outcome.job.expect("a probe job"));

    assert!(session.state().active);
    assert!(session.state().dirty, "the edit survived the question");
    assert_eq!(session.state().name, "abierto.txt");
    assert_eq!(session.display_text(), "contenido editado\n");

    let _ = fs::remove_dir_all(root);
}

/// The colouring follows the file the document writes to: its name, after
/// links are followed, is what the host hands its syntax highlighter. A
/// document with no file yet has no name to colour by.
#[test]
fn the_open_document_names_the_file_it_is_coloured_by() {
    let root = scratch("syntax-name");
    let real = root.join("config.kdl");
    let link = root.join("enlace");
    fs::write(&real, b"node 1\n").expect("write");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");

    let (session, _) = open_session(&real);
    assert_eq!(session.syntax_file_name(), "config.kdl");

    let (session, _) = open_session(&link);
    assert_eq!(
        session.syntax_file_name(),
        "config.kdl",
        "a link is coloured as the file it names"
    );
    assert!(session.state().active, "and is still perfectly editable");

    assert_eq!(new_session().syntax_file_name(), "");

    let _ = fs::remove_dir_all(root);
}

/// A brand-new document has nowhere to go until it is told, and saying so is an
/// event rather than a refusal: a document without a name is still a document.
#[test]
fn a_new_document_asks_where_it_goes_and_then_belongs_there() {
    let root = scratch("new-document");
    let destination = root.join("recien.txt");

    let mut session = new_session();
    let outcome = session.new_document();

    assert_eq!(
        outcome.event,
        Some(Event::PushText {
            text: String::new(),
            caret: 0
        })
    );
    assert!(session.state().active, "a new document is open");
    assert!(!session.has_destination());

    let _ = session.apply_display_text("primera\nsegunda\n");
    assert!(session.state().dirty);

    // Saving without a file asks, and asking writes nothing.
    let outcome = session.save();
    assert_eq!(outcome.event, Some(Event::DestinationNeeded));
    assert!(outcome.job.is_none(), "nothing may be written yet");
    assert!(!destination.exists());

    // Told where it goes, it writes and binds itself there.
    let outcome = session.save_as(&destination);
    let _ = pump(&mut session, outcome.job.expect("a save-as job"));

    assert_eq!(
        fs::read(&destination).expect("read back"),
        b"primera\nsegunda\n"
    );
    assert!(session.has_destination());
    assert!(!session.state().dirty, "saving cleaned it");
    assert_eq!(session.state().name, "recien.txt");

    // And from here it is an ordinary saved document: a plain save works.
    let _ = session.apply_display_text("primera\nsegunda\ntercera\n");
    let outcome = session.save();
    assert!(outcome.job.is_some(), "it knows where it lives now");
    let _ = pump(&mut session, outcome.job.expect("a save job"));
    assert_eq!(
        fs::read(&destination).expect("read back"),
        b"primera\nsegunda\ntercera\n"
    );

    let _ = fs::remove_dir_all(root);
}

/// Saving over a file the user picked must not quietly widen how it is
/// protected.
#[test]
fn save_as_over_an_existing_file_keeps_its_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let root = scratch("save-as-existing");
    let destination = root.join("privado.txt");
    fs::write(&destination, b"antes\n").expect("write");
    fs::set_permissions(&destination, fs::Permissions::from_mode(0o600)).expect("chmod");

    let mut session = new_session();
    let _ = session.new_document();
    let _ = session.apply_display_text("despues\n");
    let outcome = session.save_as(&destination);
    let _ = pump(&mut session, outcome.job.expect("a save-as job"));

    assert_eq!(fs::read(&destination).expect("read back"), b"despues\n");
    let mode = fs::metadata(&destination)
        .expect("stat")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "the file kept its own permissions");

    let _ = fs::remove_dir_all(root);
}

/// A destination that cannot be written leaves the document dirty and unbound,
/// with the refusal visible — never a document that thinks it was saved.
#[test]
fn a_refused_save_as_leaves_the_document_unbound() {
    let root = scratch("save-as-refused");
    let impossible = root.join("no-existe").join("archivo.txt");

    let mut session = new_session();
    let _ = session.new_document();
    let _ = session.apply_display_text("contenido\n");

    let outcome = session.save_as(&impossible);
    let _ = pump(&mut session, outcome.job.expect("a save-as job"));

    assert!(!session.has_destination(), "it is still nameless");
    assert!(session.state().dirty, "and still unsaved");
    assert!(session.state().failure.is_some(), "and says so");

    let _ = fs::remove_dir_all(root);
}

/// The whole point of the editor: a keystroke that lands while a "save as" is
/// being written and synced is in the document and not in the file, so the
/// document must still be dirty when the answer arrives.
#[test]
fn editing_during_a_save_as_leaves_the_document_dirty() {
    let root = scratch("save-as-raced");
    let destination = root.join("carrera.txt");

    let mut session = new_session();
    let _ = session.new_document();
    let _ = session.apply_display_text("primera\n");

    // The bytes leave here; the job is not answered yet.
    let job = session.save_as(&destination).job.expect("a save-as job");

    // The user keeps typing while the worker writes and syncs.
    let _ = session.apply_display_text("primera\nsegunda\n");

    let _ = pump(&mut session, job);

    assert_eq!(
        fs::read(&destination).expect("read back"),
        b"primera\n",
        "only the snapshotted bytes were written"
    );
    assert!(
        session.state().dirty,
        "the keystrokes typed during the write are not in the file"
    );
    assert!(session.has_destination(), "the file itself is adopted");

    let _ = fs::remove_dir_all(root);
}

/// And the close waiting on that write waits for the rest of the work rather
/// than taking it away with the tab.
#[test]
fn a_save_as_that_left_work_behind_does_not_close_the_document() {
    let root = scratch("save-as-raced-close");
    let destination = root.join("cierre.txt");

    let mut session = new_session();
    let _ = session.new_document();
    let _ = session.apply_display_text("primera\n");
    let _ = session.request_close();

    let outcome = session.save_and_close();
    assert_eq!(outcome.event, Some(Event::DestinationNeeded));
    let job = session.save_as(&destination).job.expect("a save-as job");
    let _ = session.apply_display_text("primera\nsegunda\n");

    let event = pump(&mut session, job);

    assert_eq!(
        event, None,
        "closing would discard the unwritten keystrokes"
    );
    assert!(session.state().active);
    assert!(session.state().dirty);

    let _ = fs::remove_dir_all(root);
}

/// Cancelling the destination chooser must disarm the pending close, or an
/// ordinary save much later closes the document on its own.
#[test]
fn cancelling_the_destination_chooser_disarms_the_pending_close() {
    let root = scratch("save-as-cancelled");
    let path = root.join("mantener.txt");
    fs::write(&path, b"contenido\n").expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.apply_display_text("contenido editado\n");
    let _ = session.request_close();
    // A document with a file saves straight away, so the armed state is reached
    // the way the host reaches it: the answer to the guarded question.
    let _ = session.save_and_close();
    let _ = session.cancel_save_as();

    // Much later, an ordinary save.
    let _ = session.apply_display_text("contenido editado otra vez\n");
    let job = session.save().job.expect("a save job");
    let event = pump(&mut session, job);

    assert_eq!(event, None, "an ordinary save must not close anything");
    assert!(session.state().active);
    assert!(!session.state().dirty);

    let _ = fs::remove_dir_all(root);
}

/// Two saves of the same document state are one write. Queueing the second
/// would snapshot the identity the first is about to replace, and its own
/// predecessor would come back as "another program changed this file".
#[test]
fn saving_twice_over_the_same_state_writes_once_and_raises_no_conflict() {
    let root = scratch("double-save");
    let path = root.join("doble.txt");
    fs::write(&path, b"antes\n").expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.apply_display_text("despues\n");

    let first = session.save().job.expect("a save job");
    assert!(
        session.save().job.is_none(),
        "the same state is already with the worker"
    );

    let _ = pump(&mut session, first);
    assert!(!session.state().dirty);
    assert_eq!(session.state().conflict, None);
    assert!(session.state().failure.is_none());

    // And a clean document writes nothing at all.
    assert!(session.save().job.is_none());

    let _ = fs::remove_dir_all(root);
}

/// A classify answer is recognised by the question it belongs to, not by its
/// age: `classify` deliberately does not move the newest-question mark, so the
/// staleness filter must not be what decides its fate.
#[test]
fn a_classify_answer_survives_an_open_asked_for_after_it() {
    let root = scratch("classify-then-open");
    let asked = root.join("preguntado.txt");
    let opened = root.join("abierto.txt");
    fs::write(&asked, b"esto es texto\n").expect("write");
    fs::write(&opened, b"otra cosa\n").expect("write");

    let mut session = new_session();
    let classify = session.classify(&asked).job.expect("a probe job");
    let open = session.open(&opened).job.expect("a probe job");

    let event = pump(&mut session, classify);
    assert_eq!(
        event,
        Some(Event::Classified {
            path: asked.canonicalize().expect("canonical"),
            editable: true
        }),
        "the question the host is waiting on must still be answered"
    );

    let _ = pump(&mut session, open);
    assert_eq!(session.state().name, "abierto.txt");

    let _ = fs::remove_dir_all(root);
}

/// Matches point into the buffer they were found in, so opening another
/// document must not leave them pointing into it.
#[test]
fn opening_another_document_clears_the_live_search() {
    let root = scratch("search-across-documents");
    let first = root.join("primero.txt");
    let second = root.join("segundo.txt");
    fs::write(&first, b"gato gato gato\n").expect("write");
    fs::write(&second, b"corto\n").expect("write");

    let (mut session, _) = open_session(&first);
    let _ = session.set_search("gato", grafita_core::search::Query::default());
    assert_eq!(session.state().search_matches, 3);

    let job = session.open(&second).job.expect("a probe job");
    let _ = pump(&mut session, job);

    assert_eq!(session.state().search_matches, 0);
    assert_eq!(session.state().search_index, None);

    // Replacing now must splice nothing: there is no selected occurrence.
    let _ = session.replace_current("perro");
    assert_eq!(session.display_text(), "corto\n");

    let _ = fs::remove_dir_all(root);
}

/// An action with more members than the undo bound is still one action: undoing
/// it must not stop half way through, in a state no user step produced.
#[test]
fn a_replace_all_larger_than_the_undo_bound_is_reversed_completely() {
    let root = scratch("replace-all-bound");
    let path = root.join("muchos.txt");
    let occurrences = 600;
    let original: String = (0..occurrences).map(|_| "x\n").collect();
    fs::write(&path, original.as_bytes()).expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.set_search("x", grafita_core::search::Query::default());
    let _ = session.replace_all("y");
    assert_eq!(
        session.display_text().matches('y').count(),
        occurrences,
        "every occurrence was replaced"
    );

    let _ = session.undo();
    assert_eq!(
        session.document().expect("document").text(),
        original,
        "one undo returns the document the user had"
    );

    let _ = fs::remove_dir_all(root);
}

/// After a replace-all nothing is selected, so "next" must find the first
/// occurrence rather than counting from an index that was never there.
#[test]
fn find_next_after_a_replace_all_selects_the_first_occurrence() {
    let root = scratch("find-after-replace-all");
    let path = root.join("siguiente.txt");
    fs::write(&path, b"a b a b a\n").expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.set_search("b", grafita_core::search::Query::default());
    // A replacement that still contains the pattern leaves occurrences behind
    // and no selection, which is the state this is about.
    let _ = session.replace_all("bb");
    assert_eq!(session.state().search_matches, 4);
    assert_eq!(session.state().search_index, None);

    let outcome = session.find_next();
    assert_eq!(
        session.state().search_index,
        Some(0),
        "the first occurrence must not be skipped"
    );
    assert_eq!(outcome.event, Some(Event::Select { start: 2, end: 3 }));

    // And from the first, backwards wraps to the last.
    let _ = session.find_previous();
    assert_eq!(session.state().search_index, Some(3));

    let _ = fs::remove_dir_all(root);
}

/// A "save as" onto a symlink writes the file the link names and leaves the
/// link in place, exactly as an ordinary save does.
#[test]
fn a_save_as_onto_a_symlink_writes_through_it() {
    let root = scratch("save-as-symlink");
    let real = root.join("real.txt");
    let link = root.join("enlace");
    fs::write(&real, b"antes\n").expect("write");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");

    let mut session = new_session();
    let _ = session.new_document();
    let _ = session.apply_display_text("despues\n");
    let job = session.save_as(&link).job.expect("a save-as job");
    let _ = pump(&mut session, job);

    assert!(
        fs::symlink_metadata(&link).expect("stat").is_symlink(),
        "the link is followed, never replaced"
    );
    assert_eq!(fs::read(&real).expect("read back"), b"despues\n");
    assert!(!session.state().dirty);

    let _ = fs::remove_dir_all(root);
}

/// A new document that nobody has typed into still has to be nameable.
///
/// The clean check exists so an unchanged *file* is not rewritten. A document
/// with no file has nothing to rewrite, and answering nothing to the save
/// shortcut left it with no way to acquire a name at all.
#[test]
fn an_untouched_new_document_can_still_be_given_a_destination() {
    let mut session = new_session();
    let outcome = session.new_document();
    assert!(matches!(outcome.event, Some(Event::PushText { .. })));
    assert!(!session.state().dirty, "a new document starts clean");

    let outcome = session.save();
    assert!(
        matches!(outcome.event, Some(Event::DestinationNeeded)),
        "a document with no file asks where it goes, however clean it is"
    );
}

/// A file nothing can classify is refused, and an encoding named for it (the
/// core still supports that, even though the window no longer offers it) makes
/// it an ordinary document that saves back byte for byte.
#[test]
fn naming_an_encoding_opens_what_the_probe_refused() {
    let root = scratch("session-encoding");
    let path = root.join("nota");
    let named = Encoding::MultiByte(grafita_core::MultiByte::Gbk);
    // EUC-JP text: detection has no reversible answer, and the bytes are also
    // valid GBK, which is the encoding named below.
    let bytes: Vec<u8> = vec![
        0xa4, 0xb3, 0xa4, 0xf3, 0xa4, 0xcb, 0xa4, 0xc1, 0xa4, 0xcf, 0xa1, 0xa2, 0xc0, 0xa4, 0xb3,
        0xa6, 0xa1, 0xa3, 0x0a,
    ];
    fs::write(&path, &bytes).expect("write");

    let (mut session, event) = open_session(&path);
    assert!(matches!(
        event,
        Some(Event::Declined {
            reason: DeclineReason::UnsupportedEncoding,
            ..
        })
    ));
    assert!(!session.state().active);

    // What the chooser does with the file the refusal left behind.
    let outcome = session.open_with(&path, named);
    let job = outcome.job.expect("an open job");
    let event = pump(&mut session, job);

    assert!(matches!(event, Some(Event::PushText { .. })));
    assert!(session.state().active);
    assert_eq!(session.state().encoding, Some(named));
    assert!(!session.state().dirty);
    assert!(session.state().failure.is_none());

    let _ = fs::remove_dir_all(root);
}

/// Re-reading is how choosing works, so a document with unsaved work is left
/// alone rather than quietly losing them.
#[test]
fn a_dirty_document_does_not_get_reread_in_another_encoding() {
    let root = scratch("session-encoding-dirty");
    let path = root.join("notas.txt");
    fs::write(&path, b"uno\n").expect("write");

    let (mut session, _event) = open_session(&path);
    let _ = session.apply_display_text("uno y algo\n");
    assert!(session.state().dirty);

    let outcome = session.reopen_with(Encoding::SingleByte(SingleByte::Windows1252));
    assert!(outcome.job.is_none());
    assert!(outcome.event.is_none());
    assert!(session.state().dirty);
    assert_eq!(session.state().encoding, Some(Encoding::Utf8));

    let _ = fs::remove_dir_all(root);
}

/// The path the window actually takes. A session probes first and opens only if
/// that probe says yes, so a document the reader understands but the probe
/// calls binary never reaches the reader at all — which is exactly how `.docx`,
/// `.epub` and PDF stayed unopenable after they were implemented.
#[test]
fn every_imported_format_survives_the_probe_the_window_runs_first() {
    let root = scratch("session-imported");
    let cases: [(&str, Vec<u8>); 3] = [
        ("report.docx", docx_bytes()),
        ("letter.rtf", br"{\rtf1\ansi Hola\par }".to_vec()),
        ("notes.txt.gz", gzip_bytes("una linea\n")),
    ];

    for (name, bytes) in cases {
        let path = root.join(name);
        fs::write(&path, &bytes).expect("write");

        let (session, event) = open_session(&path);
        assert!(
            matches!(event, Some(Event::PushText { .. })),
            "{name} must open, and got {event:?}"
        );
        assert!(session.state().active, "{name}");
        assert!(session.state().container.is_some(), "{name} is imported");
        assert!(session.state().failure.is_none(), "{name}");
    }

    let _ = fs::remove_dir_all(root);
}

fn docx_bytes() -> Vec<u8> {
    use std::io::Write;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    writer
        .start_file("word/document.xml", options)
        .expect("start");
    writer
        .write_all(
            br#"<w:document><w:body><w:p><w:r><w:t>Hola</w:t></w:r></w:p></w:body></w:document>"#,
        )
        .expect("write");
    writer.finish().expect("finish").into_inner()
}

fn gzip_bytes(text: &str) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(text.as_bytes()).expect("compress");
    encoder.finish().expect("compress")
}

/// Runs one job on a real worker and waits for its answer.
fn on_worker(job: Job) -> Completion {
    let (sender, receiver) = mpsc::channel();
    let worker = DocumentWorker::new(move |completion| {
        let _ = sender.send(completion);
    })
    .expect("start the worker");
    worker.submit(job).expect("submit");
    let completion = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("a completion");
    drop(worker);
    completion
}

#[test]
fn an_open_is_remembered_by_a_worker_job_and_receiving_it_touches_no_disk() {
    let root = scratch("recent-record");
    let store = root.join("datos").join("recent");
    let path = root.join("nota.txt");
    fs::write(&path, b"hola\n").expect("write");

    let mut session =
        DocumentSession::new(Limits::default()).with_recent_store(Some(store.clone()));
    let probe = session.open(&path).job.expect("a probe job");
    let open = session.receive(complete(probe)).job.expect("an open job");
    let outcome = session.receive(complete(open));

    assert!(matches!(outcome.event, Some(Event::PushText { .. })));
    assert!(
        !store.exists() && !store.parent().expect("a parent").exists(),
        "receiving the answer on the host's thread must not write the list"
    );
    let resolved = session.state().path.clone();
    let job = outcome.job.expect("remembering the document is a job");
    assert!(
        matches!(&job, Job::RecentChange { change: RecentChange::Record(recorded), .. } if *recorded == resolved),
        "{job:?}"
    );
    assert!(session.recent_documents().is_empty());

    let outcome = session.receive(on_worker(job));
    assert!(outcome.job.is_none() && outcome.event.is_none());
    assert!(
        session.recent_documents().is_empty(),
        "recording reads nothing back"
    );
    assert!(store.is_file());

    let refresh = session.refresh_recent().job.expect("a list job");
    let _ = session.receive(on_worker(refresh));
    assert_eq!(session.recent_documents(), [resolved]);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_document_that_no_longer_opens_is_forgotten_by_a_worker_job() {
    let root = scratch("recent-forget");
    let store = root.join("recent");
    let path = root.join("efimero.txt");
    fs::write(&path, b"pronto no estara\n").expect("write");

    let mut session =
        DocumentSession::new(Limits::default()).with_recent_store(Some(store.clone()));
    let probe = session.open(&path).job.expect("a probe job");
    let open = session.receive(complete(probe)).job.expect("an open job");
    let Job::Open { path: resolved, .. } = &open else {
        panic!("expected an open job, got {open:?}");
    };
    recent::change(&store, &RecentChange::Record(resolved.clone()));
    // The file disappears between the probe and the read.
    fs::remove_file(&path).expect("remove");
    let written = fs::read(&store).expect("the seeded list");

    let outcome = session.receive(complete(open));

    assert!(matches!(outcome.event, Some(Event::Declined { .. })));
    assert_eq!(
        fs::read(&store).expect("the list"),
        written,
        "the refusal is decided here and written by the worker"
    );
    let job = outcome.job.expect("forgetting the document is a job");
    assert!(
        matches!(
            &job,
            Job::RecentChange {
                change: RecentChange::Forget(_),
                ..
            }
        ),
        "{job:?}"
    );
    let _ = session.receive(on_worker(job));
    assert!(session.recent_documents().is_empty());
    assert!(fs::read_to_string(&store).expect("the list").is_empty());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_recent_list_is_read_on_the_worker_and_published_by_receive() {
    let root = scratch("recent-refresh");
    let store = root.join("recent");
    let kept = root.join("sigue.txt");
    fs::write(&kept, b"x").expect("write");
    recent::change(&store, &RecentChange::Record(root.join("borrado.txt")));
    recent::change(&store, &RecentChange::Record(kept.clone()));

    let mut session = DocumentSession::new(Limits::default()).with_recent_store(Some(store));
    let job = session
        .refresh_recent()
        .job
        .expect("reading the list is a job");
    assert!(matches!(job, Job::RecentList { .. }), "{job:?}");
    assert!(
        session.recent_documents().is_empty(),
        "nothing is read here"
    );

    let _ = session.receive(on_worker(job));
    assert_eq!(session.recent_documents(), [kept]);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_session_that_keeps_no_list_asks_no_recent_work() {
    let root = scratch("recent-none");
    let path = root.join("nota.txt");
    fs::write(&path, b"hola\n").expect("write");

    let mut session = new_session();
    assert!(session.refresh_recent().job.is_none());
    let probe = session.open(&path).job.expect("a probe job");
    let open = session.receive(complete(probe)).job.expect("an open job");
    let outcome = session.receive(complete(open));
    assert!(outcome.job.is_none());
    assert!(matches!(outcome.event, Some(Event::PushText { .. })));

    let _ = fs::remove_dir_all(root);
}

fn save_now(session: &mut DocumentSession) {
    let outcome = session.save();
    let job = outcome.job.expect("a save job");
    let _ = pump(session, job);
}

#[test]
fn edits_keep_terminators() {
    let root = scratch("session-edit-terminators");
    let path = root.join("crlf.txt");
    fs::write(&path, b"uno\r\ndos\r\n").expect("write");
    let (mut session, _) = open_session(&path);

    let _ = session.edit(&[Edit::Insert {
        at: Position::new(0, 3),
        text: "a\nb".to_owned(),
    }]);
    assert!(session.state().failure.is_none());
    save_now(&mut session);
    assert_eq!(fs::read(&path).expect("read"), b"unoa\r\nb\r\ndos\r\n");

    // A delete across a line break takes the terminator inside it too.
    let _ = session.edit(&[Edit::Delete {
        span: Span::ordered(Position::new(0, 4), Position::new(1, 0)),
    }]);
    save_now(&mut session);
    assert_eq!(fs::read(&path).expect("read"), b"unoab\r\ndos\r\n");

    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_edit_batch_is_one_undo_step() {
    let root = scratch("session-edit-batch");
    let path = root.join("lote.txt");
    fs::write(&path, b"uno\ndos\n").expect("write");
    let (mut session, _) = open_session(&path);

    // The second edit is in the coordinates the first left.
    let _ = session.edit(&[
        Edit::Insert {
            at: Position::new(0, 0),
            text: "x\ny".to_owned(),
        },
        Edit::Insert {
            at: Position::new(2, 0),
            text: "z".to_owned(),
        },
    ]);
    assert_eq!(session.display_text(), "x\nyuno\nzdos\n");
    assert!(session.state().dirty);

    let _ = session.undo();
    assert_eq!(session.display_text(), "uno\ndos\n");
    assert!(!session.state().dirty);
    assert!(!session.state().can_undo);

    let _ = session.redo();
    assert_eq!(session.display_text(), "x\nyuno\nzdos\n");

    // An empty batch is nothing at all.
    let before = session.revision();
    let _ = session.edit(&[]);
    assert_eq!(session.revision(), before);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn undo_reports_what_it_changed() {
    let root = scratch("session-edit-changed");
    let path = root.join("cambio.txt");
    fs::write(&path, b"uno\r\ndos\r\n").expect("write");
    let (mut session, _) = open_session(&path);

    let _ = session.edit(&[Edit::Delete {
        span: Span::ordered(Position::new(0, 1), Position::new(1, 1)),
    }]);
    assert_eq!(session.display_text(), "uos\n");

    let changed = session.undo().changed.expect("undo reports");
    assert_eq!(
        changed.span,
        Span::ordered(Position::new(0, 1), Position::new(1, 1))
    );
    assert_eq!(changed.text, "no\nd");

    let changed = session.redo().changed.expect("redo reports");
    assert_eq!(changed.span, Span::empty(Position::new(0, 1)));
    assert_eq!(changed.text, "");

    // A batch undone as one reports the span that covers all its pieces.
    let _ = session.undo();
    let _ = session.edit(&[
        Edit::Insert {
            at: Position::new(0, 0),
            text: "A".to_owned(),
        },
        Edit::Insert {
            at: Position::new(1, 0),
            text: "B".to_owned(),
        },
    ]);
    let changed = session.undo().changed.expect("undo reports");
    assert_eq!(
        changed.span,
        Span::ordered(Position::new(0, 0), Position::new(1, 0))
    );
    assert_eq!(changed.text, "uno\n");

    let _ = fs::remove_dir_all(root);
}

#[test]
fn undo_all_restores_the_bytes() {
    let root = scratch("session-edit-undo-all");
    let path = root.join("mezcla.txt");
    let original: &[u8] = b"caf\xe9\r\nuno\ndos\r\ntres\r\n";
    fs::write(&path, original).expect("write");
    let encoding = Encoding::SingleByte(SingleByte::Windows1252);
    let mut session = new_session();
    let job = session.open_with(&path, encoding).job.expect("an open job");
    let _ = pump(&mut session, job);
    assert_eq!(session.state().encoding, Some(encoding));

    let _ = session.edit(&[Edit::Insert {
        at: Position::new(0, 4),
        text: "\u{f1}".to_owned(),
    }]);
    let _ = session.edit(&[Edit::Insert {
        at: Position::new(1, 3),
        text: "\n".to_owned(),
    }]);
    let _ = session.edit(&[
        Edit::Insert {
            at: Position::new(3, 0),
            text: "a\nb".to_owned(),
        },
        Edit::Delete {
            span: Span::ordered(Position::new(0, 0), Position::new(1, 0)),
        },
    ]);
    assert!(session.state().dirty);
    while session.state().can_undo {
        let _ = session.undo();
    }
    assert!(!session.state().dirty);

    let bytes = session
        .document()
        .expect("open document")
        .to_bytes()
        .expect("encodable");
    assert_eq!(bytes, original);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn edit_out_of_range_is_refused() {
    let root = scratch("session-edit-refused");
    let path = root.join("limite.txt");
    fs::write(&path, "uno\n\u{e9}a\n".as_bytes()).expect("write");
    let (mut session, _) = open_session(&path);
    let before = session.display_text().to_owned();

    let _ = session.edit(&[Edit::Insert {
        at: Position::new(9, 0),
        text: "x".to_owned(),
    }]);
    assert!(matches!(
        session.state().failure,
        Some(Failure::Edit(PositionError::LineOutOfRange { .. }))
    ));

    let _ = session.edit(&[Edit::Insert {
        at: Position::new(1, 1),
        text: "x".to_owned(),
    }]);
    assert!(matches!(
        session.state().failure,
        Some(Failure::Edit(PositionError::NotCharBoundary { .. }))
    ));

    // The second edit of a batch is refused: the first is taken back out.
    let revision = session.revision();
    let _ = session.edit(&[
        Edit::Insert {
            at: Position::new(0, 0),
            text: "x".to_owned(),
        },
        Edit::Delete {
            span: Span::ordered(Position::new(0, 0), Position::new(0, 40)),
        },
    ]);
    assert!(matches!(
        session.state().failure,
        Some(Failure::Edit(PositionError::ColumnOutOfRange { .. }))
    ));
    assert_eq!(session.display_text(), before);
    assert_eq!(session.revision(), revision);
    assert!(!session.state().dirty);
    assert!(!session.state().can_undo);

    let _ = fs::remove_dir_all(root);
}

/// One edit of a session, run in order by a test.
type Step = Box<dyn Fn(&mut DocumentSession)>;

#[test]
fn the_matches_follow_every_kind_of_edit() {
    let root = scratch("session-search-follow");
    let path = root.join("sigue.txt");
    fs::write(&path, b"gato uno\nperro\ngato gato\nfin\n").expect("write");

    let (mut session, _) = open_session(&path);
    let query = grafita_core::search::Query::default();
    let _ = session.set_search("gato", query);
    let fresh = |session: &DocumentSession| {
        session
            .document()
            .map(|document| document.find_all("gato", query))
            .unwrap_or_default()
    };
    let at = |line, column| Position::new(line, column);
    let steps: Vec<Step> = vec![
        Box::new(move |s| {
            let _ = s.edit(&[Edit::Insert {
                at: at(1, 0),
                text: "gato\nnuevo gato\n".to_owned(),
            }]);
        }),
        Box::new(move |s| {
            let _ = s.edit(&[Edit::Delete {
                span: Span::ordered(at(0, 2), at(3, 1)),
            }]);
        }),
        Box::new(|s| drop(s.undo())),
        Box::new(|s| drop(s.redo())),
        Box::new(|s| drop(s.replace_current("perro"))),
        Box::new(|s| drop(s.apply_display_text("gato\ngato\n\ngato"))),
        Box::new(|s| drop(s.undo())),
    ];
    for (n, step) in steps.iter().enumerate() {
        step(&mut session);
        assert_eq!(session.search_matches(), fresh(&session), "after step {n}");
        assert_eq!(session.state().search_matches, fresh(&session).len());
    }

    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_undo_in_place_names_its_span_without_the_whole_text() {
    let root = scratch("session-undo-in-place");
    let path = root.join("sitio.txt");
    fs::write(&path, b"base\n").expect("write");

    let (mut session, _) = open_session(&path);
    let _ = session.apply_display_text("base\nsegunda\n");

    let undone = session.undo_in_place().expect("an undo");
    assert_eq!(undone.changed.text, "");
    assert_eq!(undone.caret, Position::new(1, 0));
    assert_eq!(session.display_text(), "base\n");
    assert!(!session.state().dirty);
    assert!(!session.state().can_undo);
    assert!(session.state().can_redo);

    let redone = session.redo_in_place().expect("a redo");
    assert_eq!(redone.changed.text, "segunda\n");
    assert_eq!(redone.caret, Position::new(2, 0));
    assert_eq!(session.display_text(), "base\nsegunda\n");
    assert!(session.state().dirty);
    assert!(session.redo_in_place().is_none(), "nothing left to redo");

    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_batch_of_edits_that_moves_lines_keeps_every_match() {
    let root = scratch("session-search-batch");
    let path = root.join("lote.txt");
    fs::write(&path, b"gato\nb\nc\ngato\ne\ngato\n").expect("write");

    let (mut session, _) = open_session(&path);
    let query = grafita_core::search::Query::default();
    let _ = session.set_search("gato", query);
    let _ = session.edit(&[
        Edit::Insert {
            at: Position::new(3, 0),
            text: "x\ny\n".to_owned(),
        },
        Edit::Insert {
            at: Position::new(0, 0),
            text: "z\n".to_owned(),
        },
    ]);
    let fresh = session
        .document()
        .map(|document| document.find_all("gato", query))
        .unwrap_or_default();
    assert_eq!(session.search_matches(), fresh);

    let _ = fs::remove_dir_all(root);
}
