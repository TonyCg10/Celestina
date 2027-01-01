//! `<input type=file>`: the click reaches Berilo as a request for a file, and
//! the answer reaches the page.

use std::{fs, time::Duration};

use berilo_engine::{Answer, Engine, Request};

use super::{click_at, next_request, serve, title, Harness};

const PAGE: &str = "<body style=margin:0><input type=file style='width:100vw;height:100vh;font-size:90vh' \
    onchange=\"document.title='file:'+this.files[0].name\" oncancel=\"document.title='file:cancel'\">\
    <script>document.title = 'ready';</script>";

pub fn file_input_asks_berilo(h: &mut Harness) -> Result<(), String> {
    let path = h.root.join("elegido.txt");
    fs::write(&path, "x").map_err(|e| e.to_string())?;
    let port = serve(PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("the page did not load")?;
    click_at(h, view, 40.0, 40.0);
    let Some((id, Request::FileChooser { .. })) = next_request(h, view, Duration::from_secs(5))
    else {
        return Err("no file request".to_owned());
    };
    h.engine.answer(id, Answer::Files(vec![path]));
    match title(h, view, "file:", Duration::from_secs(5)).as_deref() {
        Some("file:elegido.txt") => Ok(()),
        other => Err(format!("the page saw {other:?}")),
    }
}
