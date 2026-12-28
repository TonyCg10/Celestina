//! The two places that list folders outside a removal: «Restos de apps quitadas» in
//! Mantenimiento and what an installed application has created, on its card.

use std::{collections::BTreeMap, path::PathBuf};

use celestina_app::{
    controls::{button, ButtonKind},
    UiEvent, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Align, Key};
use malaquita_core::leftovers::{leftovers, removal, removed_packages, trash::Report, Identity};

use crate::{
    copy::leftovers as words,
    jobs::Job,
    source::Source,
    widgets::{label, note, plate, style},
};

use super::{
    gather, keep_choices, listed, marked, marked_bytes, profile_installed,
    quit::{apps_of, failure_card, observing_banner},
    view::rows_card,
    Listed, Observing,
};

/// What Mantenimiento's section shows.
#[derive(Clone, Debug, Default)]
pub struct Remains {
    pub rows: Vec<Listed>,
    /// `AppImage`s whose permissions could not be withdrawn.
    pub withdrawals: Vec<String>,
    pub observing: Observing,
    pub home: PathBuf,
}

impl Remains {
    /// Puts back what was ticked before this reading.
    pub fn keep(&mut self, choices: &BTreeMap<PathBuf, bool>) {
        keep_choices(&mut self.rows, choices);
    }
}

/// Lists what removed applications left; blocks.
pub fn read_remains(source: &dyn Source, calisto: &dyn calisto_client::Source) -> Remains {
    let gathered = gather(source, calisto);
    let removed = removed_packages(&source.removed_log(), &gathered.world);
    let found = leftovers(
        &gathered.world,
        &*source.disk(),
        &gathered.inventory,
        &removed,
    );
    // A row is only hidden while its `AppImage` is installed: what is pending stays kept.
    let mut withdrawals = source.kept().withdrawals;
    withdrawals.retain(|profile| !profile_installed(calisto, profile));
    Remains {
        rows: listed(found),
        withdrawals,
        observing: gathered.observing,
        home: gathered.world.home,
    }
}

/// What a card shows of an installed application.
#[derive(Clone, Debug, Default)]
pub struct Created {
    pub rows: Vec<Listed>,
    pub since: Option<String>,
    pub observing: Observing,
    pub home: PathBuf,
}

/// Lists what the installed application `targets` has created; blocks.
pub fn read_created(
    source: &dyn Source,
    calisto: &dyn calisto_client::Source,
    targets: &[Identity],
) -> Created {
    let gathered = gather(source, calisto);
    let apps = apps_of(&gathered.world, targets);
    let found = removal(&gathered.world, &*source.disk(), &gathered.inventory, &apps);
    Created {
        rows: listed(found),
        since: gathered.since,
        observing: gathered.observing,
        home: gathered.world.home,
    }
}

pub fn check_key(index: usize) -> Key {
    Key::indexed("malaquita-remains-check", index as u64)
}
pub fn move_key() -> Key {
    Key::named("malaquita-remains-move")
}
pub fn reload_key() -> Key {
    Key::named("malaquita-remains-reload")
}
pub fn withdraw_key(index: usize) -> Key {
    Key::indexed("malaquita-remains-withdraw", index as u64)
}

/// What the section's buttons ask for.
#[derive(Debug)]
pub enum RemainsEvent {
    Run(Job),
    Reload,
    /// A checkbox moved.
    Changed(PathBuf, bool),
}

/// What a click on the section does; `None` when the key is not its own.
pub fn remains_event(remains: &mut Remains, ev: &UiEvent) -> Option<RemainsEvent> {
    let key = match ev {
        UiEvent::Click(key) | UiEvent::Activate(key) => *key,
        _ => return None,
    };
    if key == reload_key() {
        return Some(RemainsEvent::Reload);
    }
    if key == move_key() {
        let paths = marked(&remains.rows);
        return (!paths.is_empty()).then(|| RemainsEvent::Run(Job::trash(paths)));
    }
    for (at, name) in remains.withdrawals.iter().enumerate() {
        if key == withdraw_key(at) {
            return Some(RemainsEvent::Run(Job::withdraw(name, name)));
        }
    }
    for (at, row) in remains.rows.iter_mut().enumerate() {
        if key == check_key(at) && row.found.evidence.selectable() {
            row.marked = !row.marked;
            return Some(RemainsEvent::Changed(row.found.path.clone(), row.marked));
        }
    }
    None
}

/// The section's blocks, in order; `failed` is what the last move left where it was.
pub fn remains_view(remains: &Remains, failed: &Report, width: f32, cx: &ViewCx<'_>) -> Vec<View> {
    let mut blocks = vec![label(
        Key::named("malaquita-remains-label"),
        words::SECTION,
        cx,
    )];
    blocks.extend(observing_banner(remains.observing, reload_key(), width, cx));
    for (at, name) in remains.withdrawals.iter().enumerate() {
        blocks.push(failure_card(
            &format!("malaquita-remains-withdraw-card{at}"),
            words::WITHDRAW_FAILED,
            name,
            Some(withdraw_key(at)),
            width,
            cx,
        ));
    }
    for (at, (path, _)) in failed.failed.iter().enumerate() {
        blocks.push(failure_card(
            &format!("malaquita-remains-failed{at}"),
            &words::move_failed(&remains.home, path),
            words::SECTION_MOVE_FAILED,
            None,
            width,
            cx,
        ));
    }
    for (at, path) in failed.partial.iter().enumerate() {
        blocks.push(failure_card(
            &format!("malaquita-remains-partial{at}"),
            &words::partly_moved(&remains.home, path),
            words::PARTIAL_TEXT,
            None,
            width,
            cx,
        ));
    }
    if remains.rows.is_empty() {
        blocks.push(note(
            Key::named("malaquita-remains-empty"),
            "info",
            words::SECTION_EMPTY,
            width,
            cx,
        ));
        return blocks;
    }
    blocks.push(rows_card(
        Key::named("malaquita-remains-rows"),
        &remains.rows,
        &remains.home,
        Some(&check_key),
        width,
        cx,
    ));
    let count = marked(&remains.rows).len();
    let sum = view::text(
        Key::named("malaquita-remains-sum"),
        &words::sum(count, marked_bytes(&remains.rows)),
        style(
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            true,
            Role::TextLo,
        ),
    )
    .elide()
    .grow()
    .min_width(0.0);
    blocks.push(
        view::row(Key::named("malaquita-remains-bar"))
            .padding_xy(cx.theme.metrics.plate_padding + cx.theme.spacing.sm, 0.0)
            .gap(cx.theme.spacing.sm)
            .align(Align::Center)
            .child(sum)
            .child(button(
                move_key(),
                words::MOVE,
                ButtonKind::Main,
                count > 0,
                cx,
            )),
    );
    blocks
}

/// The card's section: the same rows, without checkboxes.
pub fn created_view(created: &Created, width: f32, cx: &ViewCx<'_>) -> Vec<View> {
    let mut blocks = vec![label(
        Key::named("malaquita-created-label"),
        words::CARD_LABEL,
        cx,
    )];
    if created.rows.is_empty() {
        let line = view::text(
            Key::named("malaquita-created-empty"),
            words::CARD_EMPTY,
            style(
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        )
        .padding_xy(cx.theme.spacing.md, cx.theme.spacing.sm)
        .wrap();
        blocks.push(plate(
            Key::named("malaquita-created-empty-card"),
            vec![line],
            width,
            cx,
        ));
    } else {
        blocks.push(rows_card(
            Key::named("malaquita-created-rows"),
            &created.rows,
            &created.home,
            None,
            width,
            cx,
        ));
    }
    let hint = match (created.observing, &created.since) {
        (Observing::Down, _) => words::CALISTO_DOWN_TEXT.to_owned(),
        (Observing::Kept, _) => words::CALISTO_KEPT_TEXT.to_owned(),
        (Observing::Quiet, _) => words::CALISTO_QUIET_TEXT.to_owned(),
        (Observing::Yes, Some(since)) => words::card_since(&words::day(since)),
        (Observing::Yes, None) => words::CARD_STARTS_TODAY.to_owned(),
    };
    blocks.push(note(
        Key::named("malaquita-created-hint"),
        "info",
        &hint,
        width,
        cx,
    ));
    blocks
}
