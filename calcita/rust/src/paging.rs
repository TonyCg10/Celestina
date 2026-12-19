//! Moving through the pages by keyboard: the page field (opened by a click or
//! `Ctrl+G`, Enter goes, Escape cancels) and the keys of the focused pages.

use celestina_ui::{KeyMods, ListKey};

use crate::{
    bar,
    canvas::canvas_key,
    doc::{DocEffect, DocState},
    forms,
};

/// Opens the page field for typing (`Ctrl+G`, a click, Enter or Space on it):
/// the input takes the focus, empty, so what is typed replaces `"n / N"`.
/// False when there are no pages.
pub fn start(doc: &mut DocState) -> bool {
    if doc.pages.is_empty() {
        return false;
    }
    if doc.typed.is_some() {
        doc.effect(DocEffect::SetField(bar::PAGE_FIELD, String::new()));
    }
    doc.typed = Some(String::new());
    doc.page_error = None;
    doc.effect(DocEffect::Focus(bar::page_input_key()));
    true
}

/// The field's text changed.
pub fn typed(doc: &mut DocState, text: &str) {
    if doc.typed.is_some() {
        doc.typed = Some(text.to_owned());
    }
}

/// Enter in the field: goes to the page it names, or marks why not; the
/// field shows `"n / N"` again and the focus goes back to the pages.
pub fn submit(doc: &mut DocState) -> bool {
    let Some(text) = doc.typed.take() else {
        return false;
    };
    let _ = doc.submit_page(&text);
    doc.effect(DocEffect::Focus(canvas_key()));
    true
}

/// Escape in the field: nothing is gone to.
pub fn cancel(doc: &mut DocState) -> bool {
    if doc.typed.take().is_none() {
        return false;
    }
    doc.page_error = None;
    doc.effect(DocEffect::Focus(canvas_key()));
    true
}

/// A press elsewhere: the field shows `"n / N"` and drops its mark.
pub fn leave(doc: &mut DocState) -> bool {
    doc.typed.take().is_some() | doc.page_error.take().is_some()
}

/// One page on (`forward`) or back, as the Qt build's `nextPage`.
pub fn step(doc: &mut DocState, forward: bool) -> bool {
    let to = if forward {
        doc.page + 1
    } else {
        match doc.page.checked_sub(1) {
            Some(to) => to,
            None => return false,
        }
    };
    if to >= doc.pages.len() {
        return false;
    }
    doc.go_to(to);
    true
}

/// A key the focused pages (or a focused button) did not use, or a claimed
/// shortcut: PageDown and PageUp a page, Home the first, End the last.
pub fn key(doc: &mut DocState, key: ListKey, _mods: KeyMods) -> bool {
    go(doc, key)
}

pub fn go(doc: &mut DocState, key: ListKey) -> bool {
    let Some(last) = doc.pages.len().checked_sub(1) else {
        return false;
    };
    match key {
        ListKey::PageDown => step(doc, true),
        ListKey::PageUp => step(doc, false),
        ListKey::Home => {
            doc.go_to(0);
            true
        }
        ListKey::End => {
            doc.go_to(last);
            true
        }
        _ => false,
    }
}

const KEY_RETURN: u32 = 0xff0d;
const KEY_SPACE: u32 = 0x20;

/// Activation of the focused pages with no key known: the checkbox being
/// filled toggles, else the next page.
pub fn activate(doc: &mut DocState) -> bool {
    activate_by(doc, None)
}

/// [`activate`] told which key (keysym, Shift held) did it: Enter only
/// toggles a checkbox, Shift+Space goes back a page.
pub fn activate_by(doc: &mut DocState, pressed: Option<(u32, bool)>) -> bool {
    match pressed {
        Some((KEY_RETURN, _)) => forms::toggle(doc),
        Some((KEY_SPACE, true)) => forms::toggle(doc) || step(doc, false),
        _ => forms::toggle(doc) || step(doc, true),
    }
}
