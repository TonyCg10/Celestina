//! The question before a purge from the trash;
//! nothing is deleted until the person confirms.

use std::path::PathBuf;

use celestina_app::{controls::ButtonKind, Key, ViewCx};
use celestina_paint::Role;
use celestina_ui::View;

use super::{
    cancel_button, cancel_key, confirm_button, confirm_key, framed, paragraph, Answer, Confirmed,
};
use crate::copy;

#[derive(Debug)]
pub struct PurgeDialog {
    paths: Vec<PathBuf>,
}

impl PurgeDialog {
    pub fn new(paths: Vec<PathBuf>) -> PurgeDialog {
        PurgeDialog { paths }
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == confirm_key() {
            Answer::Confirm(Confirmed::Purge(self.paths.clone()))
        } else if key == cancel_key() {
            Answer::Close
        } else {
            Answer::Stay
        }
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let names: Vec<String> = self
            .paths
            .iter()
            .map(|p| {
                p.file_name()
                    .unwrap_or(p.as_os_str())
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        framed(
            "sid-purge",
            copy::PURGE_TITLE,
            vec![paragraph(
                cx,
                "sid-purge-body",
                &copy::purge_body(&names),
                Role::TextLo,
            )],
            vec![
                cancel_button(cx, copy::DIALOG_CANCEL),
                confirm_button(cx, copy::PURGE_VERB, ButtonKind::Destructive, true),
            ],
            cx,
        )
    }
}
