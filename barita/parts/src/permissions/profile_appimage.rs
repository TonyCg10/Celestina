//! Permisos: what an AppImage adds to its profile's editor: the «Origen» block, its banners,
//! Calisto's proposals, the program and icon rows. Only what the protocol's item carries is shown.

use calisto_client::{
    ActionKind, AppimageItem, AppimageScanState, ProfileItem, ProfileKey, ReviewKind,
    SignatureState, UpdateKind,
};
use celestina_app::{
    controls::{button, button_with_icon, ButtonKind},
    ViewCx,
};
use celestina_paint::Role;
use celestina_ui::{Key, View};

use crate::{
    clock,
    copy::antivirus::size,
    copy_profiles as words,
    source::Env,
    widgets::tilde,
    widgets::{shorten, tag, visible},
};

use super::profile::{banner, row, section, Note, Spec};

/// How long after its install a closed profile is still called new.
const FRESH_SECONDS: i64 = 86_400;

/// The most characters of a version in a chip.
pub const CHIP_VERSION: usize = 24;

/// The chip beside a switch Calisto proposes.
pub const PROPOSED: (&str, Role) = (words::PROPOSED, Role::AccentSoft);

pub fn malaquita_key() -> Key {
    Key::named("barita-iso-malaquita")
}

pub fn review_key() -> Key {
    Key::named("barita-iso-review")
}

/// The AppImage whose profile is `profile`, if Calisto reports one.
pub fn of(env: &Env, profile: &str) -> Option<AppimageItem> {
    env.source
        .appimages()
        .into_iter()
        .find(|app| app.profile == profile)
}

/// Whether Calisto takes a new key.
pub fn can_accept(env: &Env) -> bool {
    env.source
        .actions()
        .contains(&ActionKind::AppimageKeyAccept)
}

/// The line under a switch that is off and that the image's files suggest. It grants nothing.
pub fn proposal(app: Option<&AppimageItem>, key: &ProfileKey, on: bool) -> Option<String> {
    app.filter(|_| !on)?
        .proposals
        .iter()
        .find(|p| p.key == *key)
        .map(|p| words::proposes(&p.why))
}

/// A stamp as a day and a time, with «hoy» for today.
fn when(env: &Env, stamp: Option<&str>) -> Option<String> {
    let at = clock::parse_iso(stamp?)?;
    Some(if env.zone.local_day(at) == env.zone.local_day(env.now()) {
        words::today(&env.zone.time(at))
    } else {
        env.zone.day_time(at)
    })
}

/// Just installed and still closed, with something to propose.
fn fresh(app: &AppimageItem, profile: &ProfileItem, env: &Env) -> bool {
    let new = app
        .installed_at
        .as_deref()
        .and_then(clock::parse_iso)
        .is_some_and(|at| env.now() - at < FRESH_SECONDS);
    let values = &profile.values;
    new && !app.proposals.is_empty()
        && !(values.network || values.pulseaudio || values.dri)
        && profile.paths.is_empty()
}

pub fn banners(
    app: &AppimageItem,
    profile: &ProfileItem,
    env: &Env,
    width: f32,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    let mut out = Vec::new();
    let mut add = |note: Note<'_>| out.push(banner(note, width, cx));
    if app.scan.state == AppimageScanState::Detected {
        add(Note {
            at: 10,
            icon: "shield",
            ink: Role::Danger,
            title: Some(words::DETECTED_TITLE),
            text: &words::detected_text(app.scan.detail.as_deref()),
            action: None,
        });
    }
    if let Some(review) = &app.review {
        let title = words::review_title(
            review.version.as_deref(),
            review.kind == ReviewKind::UnsignedAfterSigned,
        );
        let open = button(
            review_key(),
            words::REVIEW,
            ButtonKind::Main,
            can_accept(env),
            cx,
        );
        add(Note {
            at: 11,
            icon: "key",
            ink: Role::Danger,
            title: Some(&title),
            text: words::REVIEW_TEXT,
            action: Some(open),
        });
    }
    let plain = [
        (
            12,
            app.electron,
            words::ELECTRON_TITLE,
            words::ELECTRON_TEXT,
        ),
        (
            13,
            fresh(app, profile, env),
            words::FRESH_TITLE,
            words::FRESH_TEXT,
        ),
    ];
    for (at, shown, title, text) in plain {
        if shown {
            add(Note {
                at,
                icon: "info",
                ink: Role::TextLo,
                title: Some(title),
                text,
                action: None,
            });
        }
    }
    out
}

/// A chip at the end of a row.
fn chip_at_end(key: &'static str, text: &str, fill: Role, cx: &ViewCx<'_>) -> Vec<View> {
    vec![tag(Key::named(key), text, fill, cx)]
}

/// A row of the origin block.
fn fact<'a>(at: u64, icon: &'static str, title: &'a str) -> Spec<'a> {
    Spec {
        id: 100 + at,
        lead: Some(icon),
        title,
        ..Spec::default()
    }
}

fn head_row(app: &AppimageItem, env: &Env, width: f32, cx: &ViewCx<'_>) -> View {
    let title = words::appimage_title(app.version.as_deref());
    let installed = app
        .installed_at
        .as_deref()
        .and_then(|at| when(env, Some(at)))
        .map(|at| words::installed_on(&at));
    let open = button_with_icon(
        malaquita_key(),
        "package",
        words::OPEN_MALAQUITA,
        ButtonKind::Normal,
        true,
        cx,
    );
    row(
        Spec {
            text: installed.as_deref(),
            trailing: vec![open],
            ..fact(0, "package", &title)
        },
        width,
        cx,
    )
}

fn signature_row(app: &AppimageItem, env: &Env, width: f32, cx: &ViewCx<'_>) -> Option<View> {
    let signature = &app.signature;
    let piece = match signature.state {
        SignatureState::Signed => {
            let print = signature.fingerprint.as_deref().map(words::short_print);
            let pinned = when(env, signature.pinned_at.as_deref());
            let text = words::signed_text(signature.uid.as_deref(), pinned.as_deref());
            let trailing = chip_at_end(
                "barita-iso-signed",
                words::SIGNED_CHIP,
                Role::AccentSoft,
                cx,
            );
            row(
                Spec {
                    mono: print.as_deref(),
                    text: Some(&text),
                    trailing,
                    ..fact(1, "key", words::SIGNED)
                },
                width,
                cx,
            )
        }
        SignatureState::Unsigned => {
            let trailing = chip_at_end(
                "barita-iso-unsigned",
                words::UNSIGNED_CHIP,
                Role::Warning,
                cx,
            );
            row(
                Spec {
                    text: Some(words::UNSIGNED_TEXT),
                    trailing,
                    ..fact(1, "circle-alert", words::UNSIGNED)
                },
                width,
                cx,
            )
        }
        SignatureState::Other(_) => return None,
    };
    Some(piece)
}

fn update_row(app: &AppimageItem, env: &Env, width: f32, cx: &ViewCx<'_>) -> View {
    let update = &app.update;
    let mut said = Vec::new();
    if update.kind == UpdateKind::None {
        said.push(words::NO_UPDATES.to_owned());
    } else {
        said.extend(update.r#where.as_deref().map(words::update_from));
        let checked = when(env, update.checked_at.as_deref());
        said.extend(checked.as_deref().map(words::update_checked));
    }
    let available = update.available.as_deref().filter(|_| app.review.is_none());
    if let Some(review) = &app.review {
        said.push(words::update_waits(review.version.as_deref()));
    } else if let Some(error) = &update.error {
        said.push(words::update_failed(error));
    } else if let Some(new) = available {
        said.push(words::update_new(new));
    } else if update.kind != UpdateKind::None && update.checked_at.is_some() {
        said.push(words::UP_TO_DATE.to_owned());
    }
    let text = said.join(" ");
    // The server's version can be long: the chip shortens it, the sentence has it whole.
    let short = available.map(|new| shorten(&visible(new), CHIP_VERSION));
    let trailing = short.map_or_else(Vec::new, |new| {
        chip_at_end("barita-iso-available", &new, Role::AccentSoft, cx)
    });
    row(
        Spec {
            mono: update.line.as_deref(),
            text: (!text.is_empty()).then_some(text.as_str()),
            trailing,
            ..fact(2, "view-refresh", words::UPDATES)
        },
        width,
        cx,
    )
}

/// The tree the profile runs, when its command names one.
fn tree_of(profile: &ProfileItem) -> Option<String> {
    let program = profile.exec.first()?;
    let at = program.find("/current/tree/")?;
    Some(tilde(&program[..at + "/current/tree".len()]))
}

fn scan_row(app: &AppimageItem, env: &Env, width: f32, cx: &ViewCx<'_>) -> Option<View> {
    let at = when(env, app.scan.at.as_deref());
    let text = match app.scan.state {
        AppimageScanState::Clean => words::scanned(at.as_deref(), None),
        AppimageScanState::Detected => words::scanned(
            at.as_deref(),
            Some(app.scan.detail.as_deref().unwrap_or("?")),
        ),
        AppimageScanState::NotScanned => words::NOT_SCANNED.to_owned(),
        AppimageScanState::Other(_) => return None,
    };
    Some(row(
        Spec {
            text: Some(&text),
            ..fact(5, "shield", words::ANTIVIRUS)
        },
        width,
        cx,
    ))
}

/// The «Origen» block, before what the profile shares.
pub fn origin(
    app: &AppimageItem,
    profile: &ProfileItem,
    env: &Env,
    width: f32,
    cx: &ViewCx<'_>,
) -> [View; 2] {
    let mut rows = vec![head_row(app, env, width, cx)];
    if let Some(job) = &app.job {
        let percent = job
            .total
            .filter(|total| *total > 0)
            .map(|total| (job.done.min(total) * 100) / total);
        let text = words::job_line(job.kind.as_str(), job.phase.as_str(), percent);
        rows.push(row(
            Spec {
                text: Some(&text),
                ..fact(6, "view-refresh", words::RUNNING_JOB)
            },
            width,
            cx,
        ));
    }
    if let Some(failure) = &app.last_failure {
        let text = words::appimage_reason(&failure.reason, &app.key, env.source.x11_support())
            .unwrap_or_else(|| words::failure_detail(failure.detail.as_deref(), &failure.reason));
        rows.push(row(
            Spec {
                text: Some(&text),
                ..fact(7, "circle-alert", words::FAILED_LAST)
            },
            width,
            cx,
        ));
    }
    rows.extend(signature_row(app, env, width, cx));
    rows.push(update_row(app, env, width, cx));
    let previous = app.previous.as_ref().map(|previous| {
        words::previous_text(
            previous.version.as_deref(),
            &size(previous.file_bytes),
            &app.key,
        )
    });
    rows.push(row(
        Spec {
            text: Some(previous.as_deref().unwrap_or(words::NO_PREVIOUS)),
            ..fact(3, "rotate-ccw", words::PREVIOUS)
        },
        width,
        cx,
    ));
    let tree = tree_of(profile).map(|tree| words::tree_mono(&tree));
    let content = words::content_text(&size(app.tree_bytes), &size(app.file_bytes));
    rows.push(row(
        Spec {
            mono: tree.as_deref(),
            text: Some(&content),
            ..fact(4, "archive-extract", words::CONTENT)
        },
        width,
        cx,
    ));
    rows.extend(scan_row(app, env, width, cx));
    // Section id 8: the profile's own take 0 to 6.
    section(
        8,
        words::ORIGIN,
        rows,
        width + 2.0 * cx.theme.metrics.plate_padding,
        cx,
    )
}

/// «Su programa»: the tree bound at `/app`, which nothing removes.
pub fn program_row(width: f32, cx: &ViewCx<'_>) -> View {
    let trailing = chip_at_end(
        "barita-iso-program-chip",
        words::ALWAYS,
        Role::ControlFill,
        cx,
    );
    row(
        Spec {
            mono: Some(words::PROGRAM_MONO),
            text: Some(words::PROGRAM_TEXT),
            trailing,
            ..fact(8, "archive-extract", words::PROGRAM)
        },
        width,
        cx,
    )
}

/// The launcher's second row: the icon taken out of the image.
pub fn icon_row(app: &AppimageItem, width: f32, cx: &ViewCx<'_>) -> Option<View> {
    let mono = words::icon_mono(&tilde(app.icon.as_deref()?));
    Some(row(
        Spec {
            mono: Some(&mono),
            ..fact(9, "app-window", words::ICON_ROW)
        },
        width,
        cx,
    ))
}
