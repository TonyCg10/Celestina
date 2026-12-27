//! The quarantine tab: the files Calisto set aside or could not move, the picked file's card with
//! giving it back or moving it, and the exemptions.

use calisto_client::{
    proto::{AllowItem, QuarantineEntry, QuarantineState, ScanKind},
    Action, ActionKind,
};
use celestina_app::{View, ViewCx};
use celestina_app_kit::page;
use celestina_paint::{Role, Weight};
use celestina_ui::Key;

use super::{
    calls::{Handled, Kind, Run},
    entries, exemptions, folder,
    rows::{action, card_of, facts, note, pill, section, weighed, Entry},
    tilde, Antivirus,
};
use crate::{
    clock::{self, parse_iso},
    copy::{antivirus as words, states::calisto_says},
    source::Env,
    widgets::{id_of, style, tag},
};

/// The one signature that names ClamAV's test file.
const TEST_SIGNATURE: &str = "Eicar-Test-Signature";
/// The hexadecimal digits of the hash the card shows.
const HASH_SHOWN: usize = 16;

/// The entry the card shows: the picked one while it exists, else the first.
fn selected<'a>(page: &Antivirus, all: &'a [QuarantineEntry]) -> Option<&'a QuarantineEntry> {
    all.iter()
        .find(|e| Some(&e.key) == page.selected.as_ref())
        .or_else(|| all.first())
}

/// How long ago `stamp` was, as a view at a row's end.
pub(super) fn ago_of(env: &Env, name: &str, stamp: &str, cx: &ViewCx<'_>) -> Option<View> {
    let ago = clock::ago(env.now(), parse_iso(stamp)?);
    let size = cx.theme.type_scale.caption;
    let view = celestina_ui::view::text(
        super::rows::key(name, 7),
        &ago,
        style(size, Weight::Regular, true, Role::TextFaint),
    );
    Some(view)
}

fn entry_row(env: &Env, file: &QuarantineEntry, picked: bool, width: f32, cx: &ViewCx<'_>) -> View {
    let name = format!("entry-{}", file.key);
    let dir = folder(&file.from);
    let glyph = match file.state {
        QuarantineState::Quarantined => "lock",
        _ => "circle-alert",
    };
    let mut entry = Entry::new(
        name.clone(),
        glyph,
        &file.name,
        words::found_in(&file.signature, &dir),
    );
    entry.tone = if file.state == QuarantineState::Gone {
        Role::TextFaint
    } else {
        Role::Warning
    };
    entry.pick = Some((Antivirus::entry_key(&file.key), picked));
    entry.trailing.extend(ago_of(env, &name, &file.at, cx));
    match file.state {
        QuarantineState::Held => {
            entry
                .trailing
                .push(pill(&name, words::NOT_MOVED, Role::DangerFill, cx));
        }
        QuarantineState::Gone => {
            entry
                .trailing
                .push(pill(&name, words::GONE, Role::ControlFill, cx));
        }
        _ => {}
    }
    entry.build(width, cx)
}

/// What the card says of where the file was found and how.
fn recognised(env: &Env, file: &QuarantineEntry) -> String {
    let how = match file.how {
        ScanKind::Arrival => Some(words::ARRIVAL),
        ScanKind::Daily => Some(words::DAILY),
        ScanKind::Quick => Some(words::QUICK),
        ScanKind::Path => Some(words::BY_YOU),
        _ => None,
    }
    .map(str::to_lowercase);
    let when = parse_iso(&file.at).map(|at| env.zone.day_time(at));
    words::recognised(&file.signature, how.as_deref(), when.as_deref())
}

fn file_card(
    page: &Antivirus,
    env: &Env,
    file: &QuarantineEntry,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let plain = |text: String| (text, Weight::Regular, Role::TextLo);
    let title = if file.signature == TEST_SIGNATURE {
        format!("{} · {}", file.name, words::TEST_FILE)
    } else {
        file.name.clone()
    };
    let mut lines = vec![(title, Weight::Semibold, Role::TextHi)];
    let from = tilde(&file.from);
    lines.push(plain(if file.state == QuarantineState::Held {
        words::is_at(&from)
    } else {
        words::was_at(&from)
    }));
    lines.push(plain(recognised(env, file)));
    let hash: String = file.sha256.chars().take(HASH_SHOWN).collect();
    lines.push(plain(words::size_and_hash(&words::size(file.size), &hash)));
    let button = match file.state {
        QuarantineState::Quarantined => {
            lines.push(plain(words::now_in(&file.key)));
            Some(action(
                Antivirus::restore_key(),
                words::RETURN_ASK,
                page.can(env, &ActionKind::QuarantineRestore),
                cx,
            ))
        }
        QuarantineState::Held => {
            lines.push((words::HELD_TEXT.to_owned(), Weight::Regular, Role::Warning));
            Some(action(
                Antivirus::move_key(),
                words::MOVE,
                page.can(env, &ActionKind::QuarantineMove),
                cx,
            ))
        }
        QuarantineState::Gone => {
            lines.push(plain(words::GONE_TEXT.to_owned()));
            None
        }
        _ => None,
    };
    // Calisto's diagnostic is English: it is quoted, never worded as the page's own.
    if let Some(reason) = &file.reason {
        lines.push(plain(calisto_says(reason)));
    }
    facts("file", &lines, button, width, cx)
}

fn exempt_row(page: &Antivirus, env: &Env, item: &AllowItem, width: f32, cx: &ViewCx<'_>) -> View {
    let signature = item.parts().map_or("", |(_, signature)| signature);
    let ago = parse_iso(&item.at).map(|at| clock::ago(env.now(), at));
    let name = format!("exempt-{}", id_of(&item.key));
    let mut entry = Entry::new(
        name,
        "check",
        &item.name,
        words::exempt(signature, &tilde(&item.from), ago.as_deref()),
    );
    entry.trailing.push(action(
        Antivirus::revoke_key(&item.key),
        words::REVOKE,
        item.parts().is_some() && page.can(env, &ActionKind::ScanAllowRevoke),
        cx,
    ));
    entry.build(width, cx)
}

fn count_chip(name: &str, count: usize, role: Role, cx: &ViewCx<'_>) -> View {
    tag(super::rows::key(name, 8), &count.to_string(), role, cx)
}

pub(super) fn blocks(page: &Antivirus, env: &Env, width: f32, cx: &ViewCx<'_>) -> View {
    let all = entries(env);
    let exempt = exemptions(env);
    let picked = selected(page, &all);
    let count = if picked.is_some() { 2 } else { 1 } + usize::from(!exempt.is_empty());
    let column = page::column_width(width, count);
    let mut cards: Vec<(View, usize)> = Vec::new();
    if let Some(picked) = picked {
        let rows: Vec<View> = all
            .iter()
            .map(|file| entry_row(env, file, file.key == picked.key, column, cx))
            .collect();
        let kept = Antivirus::quarantined(env) as usize;
        cards.push(weighed(section(
            "quarantine",
            words::LABEL_QUARANTINE,
            (kept > 0).then(|| count_chip("quarantine", kept, Role::DangerFill, cx)),
            None,
            card_of("quarantine-card", rows, column, cx),
            column,
            cx,
        )));
        cards.push((file_card(page, env, picked, column, cx), 3));
    } else {
        let row = Entry::new(
            "quarantine-empty".to_owned(),
            "check",
            words::NOTHING_IN_QUARANTINE,
            words::QUARANTINE_EMPTY_TEXT.to_owned(),
        )
        .build(column, cx);
        cards.push((card_of("quarantine-card", vec![row], column, cx), 2));
    }
    if !exempt.is_empty() {
        let rows = exempt
            .iter()
            .map(|item| exempt_row(page, env, item, column, cx))
            .collect();
        cards.push(weighed(section(
            "exempt",
            words::LABEL_EXEMPT,
            Some(count_chip("exempt", exempt.len(), Role::ControlFill, cx)),
            None,
            card_of("exempt-card", rows, column, cx),
            column,
            cx,
        )));
    }
    let hint = note("quarantine-hint", "info", words::QUARANTINE_HINT, width, cx);
    page::stack(
        "barita-av-quarantine",
        width,
        vec![page::cards("barita-av-quarantine", width, cards), hint],
    )
}

impl Antivirus {
    /// A row of the quarantine list.
    pub fn entry_key(id: &str) -> Key {
        Key::indexed("barita-av-entry", id_of(id))
    }

    /// The card's button that asks to give the file back.
    pub fn restore_key() -> Key {
        Key::named("barita-av-restore")
    }

    /// The card's button for a file that was not moved.
    pub fn move_key() -> Key {
        Key::named("barita-av-move")
    }

    /// The button that drops the exemption keyed `key`.
    pub fn revoke_key(key: &str) -> Key {
        Key::indexed("barita-av-revoke", id_of(key))
    }

    /// A click or a key on the quarantine tab.
    pub(super) fn quarantine_pressed(&mut self, key: Key, env: &Env) -> Handled {
        let all = entries(env);
        if let Some(file) = all.iter().find(|e| Self::entry_key(&e.key) == key) {
            self.selected = Some(file.key.clone());
            return Handled::taken();
        }
        if key == Self::restore_key() {
            return match selected(self, &all) {
                Some(file) => self.ask_restore(env, file),
                None => Handled::taken(),
            };
        }
        if key == Self::move_key() {
            let held = selected(self, &all).filter(|e| e.state == QuarantineState::Held);
            return match held.filter(|_| self.can(env, &ActionKind::QuarantineMove)) {
                Some(file) => {
                    let said = words::moved(&file.name);
                    let action = Action::QuarantineMove {
                        id: file.key.clone(),
                    };
                    self.call(env, Kind::Move, Run::Act(action), Some(said))
                }
                None => Handled::taken(),
            };
        }
        let exempt = exemptions(env);
        let Some(item) = exempt.iter().find(|i| Self::revoke_key(&i.key) == key) else {
            return Handled::default();
        };
        match item.parts() {
            Some((sha256, signature)) if self.can(env, &ActionKind::ScanAllowRevoke) => {
                let said = words::revoked(&item.name);
                let action = Action::ScanAllowRevoke {
                    sha256: sha256.to_owned(),
                    signature: signature.to_owned(),
                };
                self.call(env, Kind::Revoke, Run::Act(action), Some(said))
            }
            _ => Handled::taken(),
        }
    }
}
