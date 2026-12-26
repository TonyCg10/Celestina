//! What is drawn over the page: the question before a protection is lowered, the text dialog of an option and the list sheet.

use berilo_settings::{ActionId, Kind, Setting, Settings, Value};
use celestina_app::{
    controls::{button, button_with_icon, text_field, ButtonKind},
    modal::{sized, DialogSize},
    scroll_area, Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use crate::{
    k_add, k_cancel, k_change, k_close, k_entry, k_extra, k_field, k_keep, k_list, k_remove,
    k_save, lists, view::style, Ask, Entry, Facts, Page, Sheet, Texts, ENTRY, LIST_FIELDS,
};

/// The list sheet's card, and how much smaller than the window it stays.
pub const SHEET_MAX: (f32, f32) = (540.0, 560.0);
pub const SHEET_INSET: (f32, f32) = (64.0, 80.0);
/// A field of the add form.
const FIELD_ROW: f32 = 40.0;
/// The sheet's title, buttons, error line and gaps.
const SHEET_CHROME: f32 = 160.0;

fn inner(size: DialogSize, cx: &ViewCx<'_>) -> f32 {
    (size.width(cx.size.0, cx.theme) - 2.0 * cx.theme.spacing.lg).max(80.0)
}

fn heading(text: &str, room: f32) -> View {
    view::text(
        Key::named("settings-dialog-title"),
        text,
        style(17.0, Weight::Semibold, Role::TextHi),
    )
    .max_width(room)
}

fn paragraph(key: &str, text: &str, role: Role, room: f32, cx: &ViewCx<'_>) -> View {
    view::text(
        Key::named(key),
        text,
        style(cx.theme.type_scale.row_secondary, Weight::Regular, role),
    )
    .max_width(room)
}

fn buttons(children: Vec<View>) -> View {
    view::row(Key::named("settings-dialog-buttons"))
        .gap(8.0)
        .child(view::row(Key::named("settings-dialog-fill")).grow())
        .children(children)
}

fn risk_of(setting: &Setting, at: usize, texts: &Texts) -> Option<&'static str> {
    let words = texts.of(setting.id)?;
    words.risks.iter().find(|(o, _)| *o == at).map(|(_, t)| *t)
}

/// `<title>: <option in lower case>`, or on/off for a switch.
fn question(ask: &Ask, setting: &Setting, texts: &Texts) -> String {
    let words = texts.of(setting.id);
    let what = match &ask.value {
        Value::Switch(on) => (if *on { texts.on } else { texts.off }).to_owned(),
        value => words
            .and_then(|w| w.options.get(Setting::index(value)))
            .map_or_else(String::new, |o| o.to_lowercase()),
    };
    format!("{}: {what}", words.map_or(setting.id, |w| w.title))
}

fn ask_view(ask: &Ask, texts: &Texts, cx: &ViewCx<'_>) -> Option<View> {
    let setting = berilo_settings::setting(ask.id)?;
    let room = inner(DialogSize::Wide, cx);
    let risk = risk_of(setting, Setting::index(&ask.value), texts).unwrap_or("");
    let body = view::col(Key::named("settings-ask"))
        .gap(12.0)
        .child(heading(&question(ask, setting, texts), room))
        .child(paragraph("settings-ask-risk", risk, Role::TextHi, room, cx))
        // The safe button first: the dialog's focus starts there.
        .child(buttons(vec![
            button(k_keep(), texts.keep, ButtonKind::Normal, true, cx),
            button(k_change(), texts.change, ButtonKind::Normal, true, cx),
        ]));
    Some(sized(DialogSize::Wide, body))
}

fn entry_view(
    entry: &Entry,
    page: &Page,
    settings: &Settings,
    texts: &Texts,
    cx: &ViewCx<'_>,
) -> Option<View> {
    let setting = berilo_settings::setting(entry.id)?;
    let Kind::Choice {
        text: Some(text), ..
    } = setting.kind
    else {
        return None;
    };
    let room = inner(DialogSize::Wide, cx);
    let words = texts.of(setting.id)?;
    let option = words.options.get(text.option).copied().unwrap_or("");
    let error = entry.refused.then_some(texts.invalid);
    let mut body = view::col(Key::named("settings-entry-dialog"))
        .gap(12.0)
        .child(heading(&format!("{}: {option}", words.title), room))
        .child(text_field(k_entry(), ENTRY, option, error, true, cx));
    if page.entry_lowers(settings) {
        if let Some(risk) = risk_of(setting, text.option, texts) {
            body = body.child(paragraph(
                "settings-entry-risk",
                risk,
                Role::Warning,
                room,
                cx,
            ));
        }
    }
    let body = body.child(buttons(vec![
        button(k_cancel(), texts.cancel, ButtonKind::Cancel, true, cx),
        button(k_save(), texts.save, ButtonKind::Main, true, cx),
    ]));
    Some(sized(DialogSize::Wide, body))
}

fn sheet_view(
    sheet: &Sheet,
    page: &Page,
    settings: &Settings,
    texts: &Texts,
    facts: &Facts,
    cx: &ViewCx<'_>,
) -> Option<View> {
    let words = texts.lists.iter().find(|l| l.action == sheet.action)?;
    let size = DialogSize::Sheet {
        max: SHEET_MAX,
        inset: SHEET_INSET,
    };
    let room = inner(size, cx);
    let data = facts.lists.iter().find(|l| l.action == sheet.action);
    let rows = match data {
        Some(data) => data.rows.clone(),
        None => lists::rows(sheet.action, settings, texts.engines),
    };
    let mut list = view::col(Key::named("settings-sheet-rows")).gap(4.0);
    for (i, row) in rows.iter().enumerate() {
        let part = |name: &str| Key::indexed(name, i as u64);
        let width = (room - 130.0).max(80.0);
        let mut text = view::col(part("settings-sheet-text")).grow().child(
            view::text(
                part("settings-sheet-title"),
                &row.title,
                style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
            )
            .max_width(width),
        );
        if !row.detail.is_empty() {
            text = text.child(
                view::text(
                    part("settings-sheet-detail"),
                    &row.detail,
                    style(cx.theme.type_scale.caption, Weight::Regular, Role::TextLo),
                )
                .max_width(width),
            );
        }
        text.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        let mut line = view::row(part("settings-sheet-row")).gap(8.0).child(text);
        line.style.align_items = taffy::AlignItems::CENTER;
        if row.removable {
            let label = if sheet.action == ActionId::SiteData {
                texts.erase
            } else {
                texts.remove
            };
            line = line.child(button(k_remove(i), label, ButtonKind::Normal, true, cx));
        }
        list = list.child(line);
    }
    if rows.is_empty() {
        list = list.child(paragraph(
            "settings-sheet-empty",
            words.empty,
            Role::TextLo,
            room,
            cx,
        ));
    }
    let fields = words.fields.len().min(LIST_FIELDS.len());
    let height =
        size.height(cx.size.1).unwrap_or(SHEET_MAX.1) - SHEET_CHROME - fields as f32 * FIELD_ROW;
    let mut body = view::col(Key::named("settings-sheet"))
        .gap(10.0)
        .child(heading(words.title, room))
        .child(scroll_area(
            k_list(),
            &page.list_scroll,
            height.max(60.0),
            list,
        ));
    for (i, placeholder) in words.fields.iter().take(fields).enumerate() {
        let error = (sheet.refused && i + 1 == fields).then_some(words.invalid);
        body = body.child(text_field(
            k_field(i),
            LIST_FIELDS[i],
            placeholder,
            error,
            true,
            cx,
        ));
    }
    let mut end: Vec<View> = data
        .map_or(&[][..], |d| &d.extra)
        .iter()
        .enumerate()
        .map(|(i, label)| button(k_extra(i), label, ButtonKind::Destructive, true, cx))
        .collect();
    // Where something is lost, the safe button comes first: the dialog's
    // focus starts there.
    let safe_first = matches!(
        sheet.action,
        ActionId::ClearHistory | ActionId::Import | ActionId::FactoryReset
    );
    let close = if sheet.action == ActionId::Import {
        texts.keep
    } else {
        texts.close
    };
    let at = if safe_first { 0 } else { end.len() };
    end.insert(at, button(k_close(), close, ButtonKind::Cancel, true, cx));
    if fields > 0 {
        end.push(button_with_icon(
            k_add(),
            "plus",
            texts.add,
            ButtonKind::Main,
            true,
            cx,
        ));
    }
    Some(sized(size, body.child(buttons(end))))
}

/// The dialog or sheet to show over the window, if one is open.
pub fn modal(
    page: &Page,
    settings: &Settings,
    texts: &Texts,
    facts: &Facts,
    cx: &ViewCx<'_>,
) -> Option<View> {
    if let Some(ask) = &page.ask {
        return ask_view(ask, texts, cx);
    }
    if let Some(entry) = &page.entry {
        return entry_view(entry, page, settings, texts, cx);
    }
    let sheet = page.sheet.as_ref()?;
    sheet_view(sheet, page, settings, texts, facts, cx)
}
