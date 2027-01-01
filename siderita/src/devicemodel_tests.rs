//! The device workers: a burst of changes is one reload, and the Magnetita
//! worker lists, hears `Changed` and carries the actions, over a private
//! channel pair.

use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::{
    devicemodel::{gather, run_phones, PhoneRequest},
    devices::Device,
    fakes,
};

#[test]
fn a_burst_of_changes_is_one_reload() -> Result<(), Box<dyn std::error::Error>> {
    let (sender, receiver) = mpsc::channel();
    for _ in 0..5 {
        sender.send(PhoneRequest::Reload)?;
    }
    let (reload, actions) = gather(&receiver, PhoneRequest::Reload, Duration::from_millis(20));
    assert!(reload);
    assert!(actions.is_empty());
    assert!(receiver.try_recv().is_err(), "the whole burst was taken");
    Ok(())
}

#[test]
fn an_action_is_kept_in_order_and_does_not_wait_for_quiet() -> Result<(), Box<dyn std::error::Error>>
{
    let (sender, receiver) = mpsc::channel();
    sender.send(PhoneRequest::Media("a".into(), "Next".into()))?;
    let started = Instant::now();
    let (reload, actions) = gather(
        &receiver,
        PhoneRequest::Ring("a".into()),
        Duration::from_secs(5),
    );
    assert!(!reload);
    assert_eq!(
        actions,
        vec![
            PhoneRequest::Ring("a".into()),
            PhoneRequest::Media("a".into(), "Next".into())
        ]
    );
    assert!(started.elapsed() < Duration::from_secs(1));
    Ok(())
}

#[test]
fn the_phone_worker_lists_acts_and_follows_changed() -> Result<(), Box<dyn std::error::Error>> {
    let (client, server, calls) = fakes::magnetita(&[fakes::Phone {
        id: "aa11",
        name: "Galaxy",
        connected: true,
        mount: String::new(),
    }])?;
    let (requests, receiver) = mpsc::channel();
    let (listed, lists) = mpsc::channel::<Vec<Device>>();
    let again = requests.clone();
    let worker = std::thread::spawn(move || {
        run_phones(Ok(client), &receiver, again, move |devices| {
            let _ = listed.send(devices);
        });
    });
    let patience = Duration::from_secs(5);
    let first = lists.recv_timeout(patience)?;
    assert_eq!(first[0].name, "Galaxy");

    requests.send(PhoneRequest::Ring("aa11".to_owned()))?;
    // Another listing follows the action's burst only when a reload asked.
    requests.send(PhoneRequest::Reload)?;
    let second = lists.recv_timeout(patience)?;
    assert_eq!(second.len(), 1);
    assert_eq!(*calls.lock().map_err(|_| "calls")?, ["Ring aa11"]);

    // `Changed` from the daemon reloads, as an explicit request does.
    fakes::changed(&server)?;
    let third = lists.recv_timeout(patience);
    drop(requests);
    drop(server);
    let _ = worker.join();
    assert!(third.is_ok(), "Changed made the worker list again");
    Ok(())
}

#[test]
fn a_missing_bus_is_an_empty_list() {
    let (_requests, receiver) = mpsc::channel();
    let (listed, lists) = mpsc::channel::<Vec<Device>>();
    let sender = mpsc::channel().0;
    run_phones(
        Err("no bus".to_owned()),
        &receiver,
        sender,
        move |devices| {
            let _ = listed.send(devices);
        },
    );
    assert_eq!(lists.try_recv().ok(), Some(Vec::new()));
}
