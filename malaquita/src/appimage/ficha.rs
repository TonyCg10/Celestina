// language-contract: product-copy
//! The card of one installed `AppImage`: version, previous, signature, update, permissions in
//! words and the actions. It reads Calisto's item on each frame and keeps none of it.

use calisto_client::appimages::{AppimageItem, AppimageScanState, SignatureState};
use calisto_client::profiles::ProfileValues;
use calisto_client::{Source, X11Support};
use celestina_app::{
    controls::{button, ButtonKind},
    UiEvent, ViewCx,
};
use celestina_app_pieces::{row as list_row, Cut, Lead, RowSpec};
use celestina_tokens::generated::size;
use celestina_ui::{view, Align, Justify, Key, View};

use crate::{
    copy::{appimage as words, size::binary},
    leftovers::section::{created_view, Created},
    widgets::{blank, column, fact, note, plate, tile, Scroller},
};

/// What a button of the card asks the window for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FichaEvent {
    Rollback,
    Remove,
    /// Barita's permissions of this profile.
    Barita(String),
    /// Forgets the last failure.
    Dismiss,
}

pub fn rollback_key() -> Key {
    Key::named("malaquita-ficha-rollback")
}
pub fn remove_key() -> Key {
    Key::named("malaquita-ficha-remove")
}
pub fn barita_key() -> Key {
    Key::named("malaquita-ficha-barita")
}
pub fn review_key() -> Key {
    Key::named("malaquita-ficha-review")
}
pub fn dismiss_key() -> Key {
    Key::named("malaquita-ficha-dismiss")
}
fn scroll_key() -> Key {
    Key::named("malaquita-ficha-scroll")
}

/// The installed `AppImage` of `name`.
pub fn item(calisto: &dyn Source, name: &str) -> Option<AppimageItem> {
    super::installed(calisto)
        .into_iter()
        .find(|a| a.key == name)
}

#[derive(Default)]
pub struct Ficha {
    name: String,
    /// What it has created in the home, once read.
    created: Option<Created>,
    scroller: Scroller,
}

impl Ficha {
    pub fn new(name: String) -> Ficha {
        Ficha {
            name,
            created: None,
            scroller: Scroller::default(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn created(&mut self, created: Created) {
        self.created = Some(created);
    }

    pub fn event(&mut self, ev: &UiEvent, calisto: &dyn Source) -> Option<FichaEvent> {
        let key = match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => *key,
            _ => {
                self.scroller.event(ev);
                return None;
            }
        };
        let item = item(calisto, &self.name)?;
        if key == rollback_key() {
            item.previous.map(|_| FichaEvent::Rollback)
        } else if key == remove_key() {
            Some(FichaEvent::Remove)
        } else if key == barita_key() || key == review_key() {
            Some(FichaEvent::Barita(item.profile))
        } else if key == dismiss_key() {
            item.last_failure.map(|_| FichaEvent::Dismiss)
        } else {
            None
        }
    }

    pub fn tick(&mut self, cx: &mut celestina_app::TickCx<'_>) {
        self.scroller.tick(scroll_key(), cx);
    }

    pub fn view(&self, area: (f32, f32), calisto: &dyn Source, cx: &ViewCx<'_>) -> View {
        let Some(item) = item(calisto, &self.name) else {
            // An area that is not read says nothing about what is installed.
            if !super::ready(calisto) {
                let why = super::unavailable(calisto).unwrap_or(words::READING_TEXT);
                return blank(
                    "malaquita-ficha-unread",
                    "circle-alert",
                    false,
                    words::UNREAD_TITLE,
                    why,
                    None,
                    cx,
                );
            }
            return blank(
                "malaquita-ficha-missing",
                "circle-alert",
                false,
                words::GONE_TITLE,
                words::GONE_TEXT,
                None,
                cx,
            );
        };
        let values = calisto
            .profiles()
            .into_iter()
            .find(|p| p.key == item.profile)
            .map(|p| p.values);
        let width = area.0;
        let mut content = card(&item, values.as_ref(), (calisto.x11_support(), width), cx);
        if let Some(created) = &self.created {
            content = content.children(created_view(created, width, cx));
        }
        self.scroller.view(scroll_key(), content, area.1)
    }
}

fn actions(key: &'static str, buttons: Vec<View>, cx: &ViewCx<'_>) -> View {
    view::row(Key::named(key))
        .gap(cx.theme.spacing.sm)
        .align(Align::Center)
        .justify(Justify::End)
        .wrap_items()
        .children(buttons)
}

fn card(
    item: &AppimageItem,
    values: Option<&ProfileValues>,
    (x11, width): (X11Support, f32),
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let inner = width - 2.0 * theme.metrics.plate_padding;
    let head = words::card_head(item.version.as_deref());
    let head = list_row(
        Key::named("malaquita-ficha-head"),
        RowSpec {
            lead: Lead::View(tile(
                Key::named("malaquita-ficha-tile"),
                None,
                "app-window",
                size::GLYPH_TILE,
            )),
            title: &item.name,
            detail: Some(&head),
            detail_cut: Cut::End,
            selected: false,
            enabled: true,
            trailing: vec![button(
                remove_key(),
                words::REMOVE,
                ButtonKind::Destructive,
                item.job.is_none(),
                cx,
            )
            .shrink(0.0)],
        },
        cx,
    );
    let mut content = column(Key::named("malaquita-ficha-col"), width, theme).child(plate(
        Key::named("malaquita-ficha-head-card"),
        vec![head],
        width,
        cx,
    ));
    if item.scan.state == AppimageScanState::Detected {
        content = content.child(note(
            Key::named("malaquita-ficha-detected"),
            "circle-alert",
            &words::detected(item.scan.detail.as_deref()),
            width,
            cx,
        ));
    }
    if let Some(review) = &item.review {
        content = content
            .child(note(
                Key::named("malaquita-ficha-review-note"),
                "circle-alert",
                &words::review_note(review.version.as_deref()),
                width,
                cx,
            ))
            .child(actions(
                "malaquita-ficha-review-actions",
                vec![button(
                    review_key(),
                    words::REVIEW,
                    ButtonKind::Main,
                    true,
                    cx,
                )],
                cx,
            ));
    }
    if let Some(failure) = &item.last_failure {
        content = content
            .child(note(
                Key::named("malaquita-ficha-failure"),
                "circle-alert",
                &words::past_refusal(&failure.reason, x11),
                width,
                cx,
            ))
            .child(actions(
                "malaquita-ficha-failure-actions",
                vec![button(
                    dismiss_key(),
                    words::CLOSE,
                    ButtonKind::Cancel,
                    true,
                    cx,
                )],
                cx,
            ));
    }
    let mut version = vec![fact(
        0,
        words::VERSION,
        item.version.as_deref().unwrap_or(words::UNKNOWN_VERSION),
        inner,
        cx,
    )];
    if let Some(previous) = &item.previous {
        version.push(fact(
            1,
            "",
            &words::previous(previous.version.as_deref(), &binary(previous.file_bytes)),
            inner,
            cx,
        ));
        if item.running > 0 {
            version.push(fact(2, "", words::RUNNING, inner, cx));
        }
        version.push(actions(
            "malaquita-ficha-version-actions",
            vec![button(
                rollback_key(),
                words::ROLLBACK,
                ButtonKind::Normal,
                item.job.is_none(),
                cx,
            )],
            cx,
        ));
    }
    content = content.child(plate(
        Key::named("malaquita-ficha-version"),
        version,
        width,
        cx,
    ));
    let signature = match item.signature.state {
        SignatureState::Signed => words::signed(
            item.signature.uid.as_deref(),
            item.signature.fingerprint.as_deref(),
        ),
        _ => words::UNSIGNED.to_owned(),
    };
    let (granted, refused) = words::grants(values);
    let facts = vec![
        fact(3, words::SIGNATURE, &signature, inner, cx),
        fact(
            4,
            words::UPDATES,
            &words::update_line(item.update.r#where.as_deref()),
            inner,
            cx,
        ),
        fact(5, words::PERMISSIONS_HELD, &granted, inner, cx),
        fact(6, "", &refused, inner, cx),
        actions(
            "malaquita-ficha-permission-actions",
            vec![button(
                barita_key(),
                words::CHANGE_IN_BARITA,
                ButtonKind::Cancel,
                true,
                cx,
            )],
            cx,
        ),
    ];
    content.child(plate(Key::named("malaquita-ficha-facts"), facts, width, cx))
}
