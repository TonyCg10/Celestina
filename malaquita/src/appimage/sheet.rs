//! The install sheet: what Calisto says of one file, the permissions the person checks (none by
//! default) and the button that sends the install.

use std::path::{Path, PathBuf};

use calisto_client::appimages::{Inspected, PinRelation, SignatureState};
use calisto_client::profiles::ProfileKey;
use calisto_client::{Action, Reason, X11Support};
use celestina_app::{
    controls::{button, check_capsule, ButtonKind},
    UiEvent, ViewCx,
};
use celestina_app_pieces::{row as list_row, Cut, Lead, RowSpec};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::size;
use celestina_ui::{view, Align, Key, View};
use malaquita_core::appimage::{install_action, sheet_action, Choices, SheetAction};

use crate::{
    copy::{self, appimage as words},
    widgets::{blank, column, column_width, fact, label, note, plate, style, tile, Scroller},
};

/// The answer of the inspection: what the file is, why Calisto refuses it, or why it could not
/// be asked (the words to show).
pub type Answer = Result<Result<Inspected, Reason>, String>;

#[derive(Debug)]
enum State {
    Reading,
    Ready(Box<Inspected>),
    Refused(Reason),
    Failed(String),
}

/// What a click on the sheet asks of the window.
#[derive(Debug)]
pub enum SheetEvent {
    Install { title: String, action: Action },
    Cancel,
    Retry,
}

pub fn install_key() -> Key {
    Key::named("malaquita-sheet-install")
}
pub fn cancel_key() -> Key {
    Key::named("malaquita-sheet-cancel")
}
pub fn retry_key() -> Key {
    Key::named("malaquita-sheet-retry")
}
pub fn scroll_key() -> Key {
    Key::named("malaquita-sheet-scroll")
}
pub fn permission_key(index: usize) -> Key {
    Key::indexed("malaquita-sheet-permission", index as u64)
}

/// What Calisto's state changes in the sheet.
#[derive(Debug, Clone, Copy)]
pub struct Calisto {
    pub panic: bool,
    pub busy: bool,
    pub x11: X11Support,
}

/// One file's sheet. A new one starts with every permission off.
#[derive(Debug)]
pub struct Sheet {
    path: PathBuf,
    generation: u64,
    state: State,
    choices: Choices,
    scroller: Scroller,
}

impl Sheet {
    pub fn new(path: PathBuf, generation: u64) -> Sheet {
        Sheet {
            path,
            generation,
            state: State::Reading,
            choices: Choices::default(),
            scroller: Scroller::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn choices(&self) -> Choices {
        self.choices
    }

    /// Takes the inspection `generation` asked; a late answer for an older file is dropped.
    pub fn answer(&mut self, generation: u64, answer: Answer) {
        if generation != self.generation {
            return;
        }
        self.state = match answer {
            Ok(Ok(inspected)) => State::Ready(Box::new(inspected)),
            Ok(Err(reason)) => State::Refused(reason),
            Err(why) => State::Failed(why),
        };
    }

    pub fn title(&self) -> String {
        match &self.state {
            State::Ready(found) => words::install_title(&found.display),
            _ => words::TITLE.to_owned(),
        }
    }

    /// The permissions the sheet offers: only those the image suggests, and only for a first
    /// install (an update keeps what the profile has).
    fn offered(found: &Inspected) -> Vec<(ProfileKey, &str)> {
        if found.exists.is_some() {
            return Vec::new();
        }
        found
            .proposals
            .iter()
            .filter(|p| {
                matches!(
                    p.key,
                    ProfileKey::Network | ProfileKey::Dri | ProfileKey::Pulseaudio
                )
            })
            .map(|p| (p.key.clone(), p.why.as_str()))
            .collect()
    }

    pub fn event(&mut self, ev: &UiEvent, x11: X11Support) -> Option<SheetEvent> {
        let key = match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => *key,
            _ => {
                self.scroller.event(ev);
                return None;
            }
        };
        if key == cancel_key() {
            return Some(SheetEvent::Cancel);
        }
        if key == retry_key() {
            return Some(SheetEvent::Retry);
        }
        let State::Ready(found) = &self.state else {
            return None;
        };
        if key == install_key() {
            let action = install_action(self.path.to_str()?, found, self.choices, x11)?;
            return Some(SheetEvent::Install {
                title: words::job_title(&found.display),
                action,
            });
        }
        let picked = Self::offered(found)
            .into_iter()
            .enumerate()
            .find(|(at, _)| key == permission_key(*at))
            .map(|(_, (key, _))| key)?;
        if let Some(slot) = slot(&mut self.choices, &picked) {
            *slot = !*slot;
        }
        None
    }

    pub fn tick(&mut self, cx: &mut celestina_app::TickCx<'_>) {
        self.scroller.tick(scroll_key(), cx);
    }

    /// The sheet for an area `area` px.
    pub fn view(&self, area: (f32, f32), calisto: Calisto, cx: &ViewCx<'_>) -> View {
        match &self.state {
            State::Reading => blank(
                "malaquita-sheet-reading",
                "package",
                true,
                words::READING_TITLE,
                words::READING_TEXT,
                None,
                cx,
            ),
            State::Refused(reason) => blank(
                "malaquita-sheet-refused",
                "circle-alert",
                false,
                words::REFUSED_TITLE,
                &words::refusal(reason),
                Some(button(
                    cancel_key(),
                    words::CLOSE,
                    ButtonKind::Normal,
                    true,
                    cx,
                )),
                cx,
            ),
            State::Failed(why) => blank(
                "malaquita-sheet-failed",
                "circle-alert",
                false,
                words::FAILED_TITLE,
                why,
                Some(button(
                    retry_key(),
                    copy::panel::RETRY,
                    ButtonKind::Normal,
                    true,
                    cx,
                )),
                cx,
            ),
            State::Ready(found) => self.ready(found, area, calisto, cx),
        }
    }

    fn ready(
        &self,
        found: &Inspected,
        area: (f32, f32),
        calisto: Calisto,
        cx: &ViewCx<'_>,
    ) -> View {
        let Calisto { panic, busy, x11 } = calisto;
        let theme = cx.theme;
        let width = column_width(area.0);
        let inner = width - 2.0 * theme.metrics.plate_padding;
        let file = self
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let version = found.version.as_deref();
        let head = words::head_line(version, &file);
        let head = list_row(
            Key::named("malaquita-sheet-head"),
            RowSpec {
                lead: Lead::View(tile(
                    Key::named("malaquita-sheet-tile"),
                    None,
                    "app-window",
                    size::GLYPH_TILE,
                )),
                title: &found.display,
                detail: Some(&head),
                detail_cut: Cut::Middle,
                selected: false,
                enabled: true,
                trailing: Vec::new(),
            },
            cx,
        );
        let mut content = column(Key::named("malaquita-sheet-col"), width, theme).child(plate(
            Key::named("malaquita-sheet-head-card"),
            vec![head],
            width,
            cx,
        ));
        let action = sheet_action(found, x11);
        let installed = found.exists.as_ref().and_then(|e| e.version.as_deref());
        if let Some(text) = words::relation_note(action, installed, version, x11) {
            content = content.child(note(
                Key::named("malaquita-sheet-relation"),
                "info",
                &text,
                width,
                cx,
            ));
        }
        let signature = match found.signature.state {
            SignatureState::Signed => words::signed(
                found.signature.uid.as_deref(),
                found.signature.fingerprint.as_deref(),
            ),
            _ => words::UNSIGNED.to_owned(),
        };
        let mut facts = vec![
            fact(
                0,
                words::SIZE,
                &words::sizes(found.file_bytes, found.tree_bytes_estimate),
                inner,
                cx,
            ),
            fact(1, words::SIGNATURE, &signature, inner, cx),
            fact(
                2,
                words::UPDATES,
                &words::update_line(found.update.r#where.as_deref()),
                inner,
                cx,
            ),
        ];
        if found.x11.is_some() && action != SheetAction::NeedsX11 {
            facts.push(fact(5, words::WINDOWS, words::OWN_X11, inner, cx));
        }
        if found.electron {
            facts.push(fact(3, words::ELECTRON, words::ELECTRON_TEXT, inner, cx));
        }
        content = content.child(plate(Key::named("malaquita-sheet-facts"), facts, width, cx));
        if found.signature.pin == PinRelation::Changed {
            content = content.child(note(
                Key::named("malaquita-sheet-pin"),
                "circle-alert",
                words::PIN_CHANGED,
                width,
                cx,
            ));
        }
        let offered = Self::offered(found);
        if action == SheetAction::Install {
            content = content.child(label(
                Key::named("malaquita-sheet-permissions-label"),
                words::PERMISSIONS,
                cx,
            ));
            let mut rows: Vec<View> = offered
                .iter()
                .enumerate()
                .map(|(at, (key, why))| {
                    let title = words::permission(key);
                    let mut choices = self.choices;
                    let on = slot(&mut choices, key).is_some_and(|on| *on);
                    list_row(
                        Key::indexed("malaquita-sheet-permission-row", at as u64),
                        RowSpec {
                            lead: Lead::None,
                            title,
                            detail: Some(why),
                            detail_cut: Cut::Wrap,
                            selected: false,
                            enabled: true,
                            trailing: vec![check_capsule(permission_key(at), on, true, cx)
                                .label(title.to_owned())
                                .shrink(0.0)],
                        },
                        cx,
                    )
                })
                .collect();
            if rows.is_empty() {
                rows.push(fact(4, "", words::NO_PERMISSIONS, inner, cx));
            }
            content = content.child(plate(
                Key::named("malaquita-sheet-permissions"),
                rows,
                width,
                cx,
            ));
        }
        if panic {
            content = content.child(note(
                Key::named("malaquita-sheet-panic"),
                "circle-alert",
                words::PANIC,
                width,
                cx,
            ));
        }
        if busy {
            content = content.child(note(
                Key::named("malaquita-sheet-busy"),
                "info",
                words::BUSY_NOTE,
                width,
                cx,
            ));
        }
        content = content.child(self.foot(action, version, width, cx));
        self.scroller.view(scroll_key(), content, area.1)
    }

    fn foot(
        &self,
        action: SheetAction,
        version: Option<&str>,
        width: f32,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let summary = words::summary(self.choices);
        let text = style(
            theme.type_scale.row_secondary,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let mut row = view::row(Key::named("malaquita-sheet-foot"))
            .width(width)
            .gap(theme.spacing.sm)
            .align(Align::Center)
            .wrap_items()
            .child(
                view::text(Key::named("malaquita-sheet-summary"), &summary, text)
                    .grow()
                    .min_width(0.0)
                    .wrap(),
            );
        let verb = words::verb(action, version);
        let close = if verb.is_some() {
            copy::panel::CANCEL
        } else {
            words::CLOSE
        };
        row = row.child(button(cancel_key(), close, ButtonKind::Cancel, true, cx));
        if let Some(verb) = verb {
            row = row.child(button(install_key(), &verb, ButtonKind::Main, true, cx));
        }
        row
    }
}

/// The choice a permission's switch turns; none for a key the sheet does not offer.
fn slot<'a>(choices: &'a mut Choices, key: &ProfileKey) -> Option<&'a mut bool> {
    match key {
        ProfileKey::Network => Some(&mut choices.network),
        ProfileKey::Dri => Some(&mut choices.dri),
        ProfileKey::Pulseaudio => Some(&mut choices.pulseaudio),
        _ => None,
    }
}
