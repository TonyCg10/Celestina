//! The window's side of a page's file request.

use std::path::PathBuf;

use berilo_engine::{ChooserMode, EngineEvent, Request, RequestId};
use celestina_app::App;

use super::bench::*;
use crate::guard::Loaded;

#[test]
fn a_file_request_opens_the_dialog_and_gets_the_answer() -> Result<(), &'static str> {
    let mut b = Bench::new();
    b.browser
        .guard
        .loaded(Loaded::default(), std::time::Instant::now());
    let view = b.browser.active_view().ok_or("no view")?;
    let request = Request::FileChooser {
        mode: ChooserMode::Open,
        title: String::new(),
        default_name: String::new(),
        accept: vec![".png".to_owned()],
    };
    let event = EngineEvent::Request {
        view,
        id: RequestId(7),
        request,
    };
    let mut cx = b.main.cx();
    b.browser
        .pump_window(vec![event], std::time::Instant::now(), &mut cx);
    b.browser.open_page_chooser(&mut cx);
    let (tag, _) = b.main.asks.choose.take().ok_or("no dialog")?;
    let chosen = vec![PathBuf::from("/tmp/a.png")];
    App::chosen(&mut b.browser, tag, chosen.clone(), &mut b.main.cx());
    assert_eq!(b.browser.engine.answers, [(RequestId(7), chosen)]);
    Ok(())
}

#[test]
fn a_second_request_and_a_save_get_nothing() -> Result<(), &'static str> {
    let mut b = Bench::new();
    b.browser
        .guard
        .loaded(Loaded::default(), std::time::Instant::now());
    let view = b.browser.active_view().ok_or("no view")?;
    let ask = |b: &mut Bench, id: u64, mode: ChooserMode| {
        let request = Request::FileChooser {
            mode,
            title: String::new(),
            default_name: String::new(),
            accept: Vec::new(),
        };
        let event = EngineEvent::Request {
            view,
            id: RequestId(id),
            request,
        };
        let mut cx = b.main.cx();
        b.browser
            .pump_window(vec![event], std::time::Instant::now(), &mut cx);
        b.browser.open_page_chooser(&mut cx);
    };
    ask(&mut b, 1, ChooserMode::Open);
    let (tag, _) = b.main.asks.choose.take().ok_or("no dialog")?;
    ask(&mut b, 2, ChooserMode::Open);
    ask(&mut b, 3, ChooserMode::Save);
    assert!(b.main.asks.choose.is_none());
    App::chosen(&mut b.browser, tag, Vec::new(), &mut b.main.cx());
    let ids: Vec<u64> = b.browser.engine.answers.iter().map(|a| a.0 .0).collect();
    assert_eq!(ids, [2, 3, 1]);
    Ok(())
}
