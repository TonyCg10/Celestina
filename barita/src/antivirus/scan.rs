//! Antivirus, scan tab: banners, the running or held scan, the ways to start one, the watched
//! folders, the signatures and the last scans; and the boards for ClamAV missing or switched off.

use calisto_client::{
    proto::{EngineItem, EngineState, ScanKind, ScanRunItem, WatchKind, Watched},
    ActionKind,
};
use celestina_app::{
    controls::{button_with_icon, icon_button, ButtonKind, Label},
    View, ViewCx,
};
use celestina_app_kit::page;
use celestina_paint::Role;
use celestina_tokens::generated::{control, icon};
use celestina_ui::view;
use taffy::LengthPercentage;

use crate::{
    clock::parse_iso,
    copy::antivirus as words,
    source::Env,
    states,
    widgets::{blank, note as hint_line},
};

use super::{
    days_since, held_daily, job_title, name_of,
    quarantine::ago_of,
    rows::{action, action_with, card_of, key, note, pill, section, weighed, Entry},
    runs, stoppable, takes_scan, tilde, when, Antivirus,
};

/// The indent of the rows that list what the quick scan reads, past the icon of the row above.
const INDENT: f32 = icon::MD;
const METER_HEIGHT: f32 = 4.0;

/// The board for ClamAV not installed.
pub(super) fn missing(area: (f32, f32), cx: &ViewCx<'_>) -> View {
    let mut extras: Vec<View> = words::MISSING_COMMANDS
        .iter()
        .zip(["barita-av-command-1", "barita-av-command-2"])
        .map(|(command, name)| states::code_line(name, command, cx))
        .collect();
    extras.push(action_with(
        Antivirus::copy_key(),
        "copy",
        words::COPY_COMMANDS,
        true,
        cx,
    ));
    blank(
        "barita-av-missing",
        "search",
        words::MISSING_TITLE,
        words::MISSING_TEXT,
        extras,
        area,
        cx,
    )
}

/// The board for the antivirus switched off in Calisto's configuration.
pub(super) fn off(area: (f32, f32), cx: &ViewCx<'_>) -> View {
    let extras = vec![
        states::code_line("barita-av-off-file", words::OFF_FILE, cx),
        states::code_line("barita-av-off-line", words::OFF_LINE, cx),
    ];
    blank(
        "barita-av-off",
        "power",
        words::OFF_TITLE,
        words::OFF_TEXT,
        extras,
        area,
        cx,
    )
}

/// One warning at most: the engine that does not start, then old signatures, then the late pass.
fn banner(
    page: &Antivirus,
    env: &Env,
    engine: &EngineItem,
    width: f32,
    cx: &ViewCx<'_>,
) -> Option<View> {
    let idle = page.can_scan(env) && takes_scan(engine);
    if engine.state == EngineState::Unavailable {
        let reason = engine
            .reason
            .as_deref()
            .unwrap_or(crate::copy::states::NO_REASON);
        let mut entry = Entry::new(
            "fail".to_owned(),
            "circle-alert",
            words::FAIL_TITLE,
            crate::copy::states::calisto_says(reason),
        );
        entry.tone = Role::Danger;
        entry.trailing = vec![action_with(
            Antivirus::retry_key(),
            "view-refresh",
            words::RETRY,
            idle,
            cx,
        )];
        let row = entry.build(width, cx);
        return Some(card_of("banner", vec![row], width, cx));
    }
    if engine.old {
        let days = days_since(env, engine.signatures.built.as_deref());
        let since = engine
            .signatures
            .fetched
            .as_deref()
            .and_then(parse_iso)
            .map(|at| env.zone.day(at));
        let title = words::old_title(days);
        let mut entry = Entry::new(
            "old".to_owned(),
            "circle-alert",
            &title,
            words::old_text(since.as_deref()),
        );
        entry.tone = Role::Warning;
        entry.trailing = vec![action_with(
            Antivirus::copy_key(),
            "copy",
            words::COPY_COMMAND,
            true,
            cx,
        )];
        let row = entry.build(width, cx);
        return Some(card_of("banner", vec![row], width, cx));
    }
    if engine.daily.late {
        let text = words::late(days_since(env, engine.daily.last.as_deref()));
        let button = action(Antivirus::run_now_key(), words::RUN_NOW, idle, cx);
        let mut block = view::col(key("late", 0))
            .width(width)
            .gap(cx.theme.spacing.sm)
            .child(hint_line(key("late", 1), "hourglass", &text, cx).width(width));
        block = block.child(
            view::row(key("late", 2))
                .padding_xy(cx.theme.spacing.lg, 0.0)
                .child(button),
        );
        return Some(block);
    }
    None
}

/// The scan that runs, or the daily pass on hold.
fn run_card(
    page: &Antivirus,
    env: &Env,
    engine: &EngineItem,
    width: f32,
    cx: &ViewCx<'_>,
) -> Option<View> {
    let free = page.can_scan(env);
    let Some(job) = engine.job.as_ref() else {
        let run = held_daily(env, engine)?;
        let mut entry = Entry::new(
            "run".to_owned(),
            "search",
            words::DAILY_PAUSED,
            words::on_hold(run.files),
        );
        entry.trailing = vec![action(Antivirus::resume_key(), words::RESUME, free, cx)];
        let row = entry.build(width, cx);
        return Some(card_of("running", vec![row], width, cx));
    };
    let text = if job.paused {
        words::job_paused(&words::progress(job.done, job.total, None))
    } else {
        let current = job.current.as_deref().map(tilde);
        words::progress(job.done, job.total, current.as_deref())
    };
    let mut entry = Entry::new("run".to_owned(), "search", job_title(job), text);
    if stoppable(job) {
        entry.trailing = vec![button_with_icon(
            Antivirus::stop_key(),
            "circle-stop",
            words::STOP,
            ButtonKind::Destructive,
            free,
            cx,
        )];
    }
    let row = entry.build(width, cx);
    // No total yet: an empty meter.
    let share = job.total.filter(|all| *all > 0).map_or(0.0, |all| {
        (job.done as f64 / all as f64).clamp(0.0, 1.0) as f32
    });
    let room = width - 2.0 * cx.theme.metrics.plate_padding - 2.0 * cx.theme.spacing.md;
    let fill = view::col(key("meter", 1))
        .size(room * share, METER_HEIGHT)
        .radius(METER_HEIGHT / 2.0)
        .fill(Role::Accent);
    let meter = view::row(key("meter", 0))
        .size(room, METER_HEIGHT)
        .radius(METER_HEIGHT / 2.0)
        .fill(Role::ControlFill)
        .child(fill);
    let mut slot = view::row(key("meter", 2))
        .height(METER_HEIGHT + cx.theme.spacing.sm)
        .child(meter);
    slot.style.padding.left = LengthPercentage::length(cx.theme.spacing.md);
    Some(card_of("running", vec![row, slot], width, cx))
}

fn now_section(
    page: &Antivirus,
    env: &Env,
    engine: &EngineItem,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let idle = page.can_scan(env) && takes_scan(engine);
    let mut quick = Entry::new(
        "quick".to_owned(),
        "zap",
        words::QUICK,
        words::QUICK_SUB.to_owned(),
    );
    let chevron = if page.what_open {
        "chevron-up"
    } else {
        "chevron-down"
    };
    quick.trailing = vec![
        action(Antivirus::quick_key(), words::EXAMINE, idle, cx),
        icon_button(
            Antivirus::what_key(),
            chevron,
            Label::new(words::WHAT_IT_READS),
            true,
            cx,
        ),
    ];
    let mut rows = vec![quick.build(width, cx)];
    if page.what_open {
        let mut listed: Vec<(&str, &str, &str)> = words::QUICK_LIST.to_vec();
        listed.push(("info", words::NOT_READ_TITLE, words::NOT_READ_TEXT));
        for (index, (glyph, title, sub)) in listed.into_iter().enumerate() {
            let mut entry = Entry::new(format!("what-{index}"), glyph, title, sub.to_owned());
            entry.indent = INDENT + cx.theme.spacing.md;
            rows.push(entry.build(width, cx));
        }
    }
    let mut pick = Entry::new(
        "path".to_owned(),
        "search",
        words::PICK_TITLE,
        words::PICK_TEXT.to_owned(),
    );
    pick.trailing = vec![action(Antivirus::pick_key(), words::PICK, idle, cx)];
    rows.push(pick.build(width, cx));
    let card = card_of("now-card", rows, width, cx);
    section("now", words::LABEL_NOW, None, None, card, width, cx)
}

fn folder_row(
    page: &Antivirus,
    env: &Env,
    index: usize,
    folder: &Watched,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let name = name_of(&folder.path);
    let glyph = match name {
        "Descargas" | "Downloads" => "folder-down",
        "appimages" => "package",
        _ => "folder",
    };
    let path = tilde(&folder.path);
    let sub = if folder.exists {
        words::folder(&path, folder.files)
    } else {
        words::folder_missing(&path)
    };
    let row_name = format!("folder-{index}");
    let mut entry = Entry::new(row_name.clone(), glyph, name, sub);
    if folder.exists {
        entry
            .trailing
            .push(pill(&row_name, words::WATCHED, Role::Success, cx));
    }
    if folder.kind == WatchKind::Added {
        let enabled = page.can(env, &ActionKind::ScanPathRemove);
        entry.trailing.push(icon_button(
            Antivirus::remove_key(&folder.path),
            "x",
            Label::new(words::STOP_WATCHING),
            enabled,
            cx,
        ));
    } else {
        // The room of the × the other rows have, so «vigilada» lines up.
        entry.trailing.push(
            view::row(celestina_ui::Key::indexed(
                "barita-scan-no-remove",
                index as u64,
            ))
            .size(control::ICON_BUTTON_SIZE, control::ICON_BUTTON_SIZE),
        );
    }
    entry.build(width, cx)
}

fn daily_row(env: &Env, engine: &EngineItem, width: f32, cx: &ViewCx<'_>) -> View {
    let last = engine.daily.last.as_deref();
    let sub = match last.and_then(parse_iso) {
        Some(at) if engine.daily.late => words::daily_pending(&env.zone.day(at)),
        _ => words::daily_done(last.and_then(|stamp| when(env, stamp)).as_deref()),
    };
    Entry::new("daily".to_owned(), "moon", words::DAILY, sub).build(width, cx)
}

fn watched_section(
    page: &Antivirus,
    env: &Env,
    engine: &EngineItem,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let mut rows: Vec<View> = engine
        .watched
        .iter()
        .enumerate()
        .map(|(index, folder)| folder_row(page, env, index, folder, width, cx))
        .collect();
    rows.push(daily_row(env, engine, width, cx));
    let card = card_of("watched-card", rows, width, cx);
    let add = action_with(
        Antivirus::add_key(),
        "folder-plus",
        words::ADD_FOLDER,
        page.can(env, &ActionKind::ScanPathAdd),
        cx,
    );
    section(
        "watched",
        words::LABEL_WATCHED,
        None,
        Some(add),
        card,
        width,
        cx,
    )
}

fn signatures_section(env: &Env, engine: &EngineItem, width: f32, cx: &ViewCx<'_>) -> View {
    let signatures = &engine.signatures;
    let fetched = signatures.fetched.as_deref();
    let updated = if engine.old {
        fetched
            .and_then(parse_iso)
            .map(|at| words::last_update(&env.zone.day(at)))
    } else {
        fetched
            .and_then(|stamp| when(env, stamp))
            .map(|when| words::updated(&when))
    };
    let mut parts: Vec<String> = updated.into_iter().collect();
    if signatures.count > 0 {
        parts.push(words::signature_count(signatures.count));
    }
    if let Some(version) = &engine.clamav {
        parts.push(words::clamav(version));
    }
    parts.push(words::FRESHCLAM.to_owned());
    let title = if engine.old {
        words::signatures_age(days_since(env, signatures.built.as_deref()))
    } else {
        words::UP_TO_DATE.to_owned()
    };
    let glyph = if engine.old { "circle-alert" } else { "check" };
    let mut entry = Entry::new("signatures".to_owned(), glyph, &title, parts.join(" · "));
    if engine.old {
        entry.tone = Role::Warning;
    }
    let row = entry.build(width, cx);
    let card = card_of("signatures-card", vec![row], width, cx);
    section("sig", words::LABEL_SIGNATURES, None, None, card, width, cx)
}

/// What a history row calls a scope: a path as written from `~`, a protocol word in Spanish.
fn scope_words(scope: &str) -> String {
    match scope {
        "watched" => words::WATCHED_FOLDERS.to_owned(),
        "quick" => words::QUICK.to_owned(),
        "daily" => words::DAILY.to_owned(),
        path if path.starts_with('/') => tilde(path),
        _ => words::ANALYSIS.to_owned(),
    }
}

fn history_row(
    env: &Env,
    engine: &EngineItem,
    run: &ScanRunItem,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let path = run.scope.starts_with('/').then(|| tilde(&run.scope));
    let watched = || {
        let names: Vec<&str> = engine
            .watched
            .iter()
            .filter(|w| w.exists)
            .map(|w| name_of(&w.path))
            .collect();
        (run.scope == "watched" && !names.is_empty()).then(|| names.join(", "))
    };
    let (glyph, kind, title, place) = match run.kind {
        ScanKind::Arrival => (
            "folder-down",
            words::ARRIVAL,
            match &path {
                Some(path) => name_of(path).to_owned(),
                None => words::ARRIVAL_BATCH.to_owned(),
            },
            match &path {
                Some(path) => path.rsplit_once('/').map(|(dir, _)| dir.to_owned()),
                None => watched(),
            },
        ),
        ScanKind::Daily => ("moon", words::DAILY, words::DAILY.to_owned(), watched()),
        ScanKind::Quick => ("zap", words::QUICK, words::QUICK.to_owned(), None),
        _ => (
            "search",
            words::BY_YOU,
            match run.scope.as_str() {
                "quick" | "daily" => scope_words(&run.scope),
                scope if path.is_none() && scope != "watched" => words::ANALYSIS.to_owned(),
                scope => words::analysis_of(&scope_words(scope)),
            },
            Some(words::BY_YOU_WHERE.to_owned()),
        ),
    };
    let mut parts = vec![kind.to_owned()];
    parts.extend(place);
    parts.push(if run.found == 0 {
        words::nothing(run.files, run.seconds)
    } else {
        // No run says which files it found, nor whether each was moved.
        words::SEE_QUARANTINE.to_owned()
    });
    if run.allowed > 0 {
        parts.push(words::allowed(run.allowed));
    }
    if run.errors > 0 {
        parts.push(words::errors(run.errors));
    }
    if run.stopped {
        parts.push(words::STOPPED_EARLY.to_owned());
    }
    let name = format!("run-{}", run.key);
    let mut entry = Entry::new(name.clone(), glyph, &title, parts.join(" · "));
    entry.trailing.extend(ago_of(env, &name, &run.at, cx));
    if run.found > 0 {
        entry.tone = Role::Warning;
        entry.trailing.push(pill(
            &name,
            &words::detections(run.found),
            Role::DangerFill,
            cx,
        ));
    }
    entry.build(width, cx)
}

fn history_section(env: &Env, engine: &EngineItem, width: f32, cx: &ViewCx<'_>) -> View {
    let mut rows: Vec<View> = runs(env)
        .iter()
        .map(|run| history_row(env, engine, run, width, cx))
        .collect();
    if rows.is_empty() {
        let empty = Entry::new(
            "no-history".to_owned(),
            "search",
            words::NO_HISTORY,
            String::new(),
        );
        rows.push(empty.build(width, cx));
    }
    let card = card_of("history-card", rows, width, cx);
    section("history", words::LABEL_HISTORY, None, None, card, width, cx)
}

/// The scan tab: banner above, the cards in columns, the notes below.
pub(super) fn blocks(
    page: &Antivirus,
    env: &Env,
    engine: &EngineItem,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let has_run = engine.job.is_some() || held_daily(env, engine).is_some();
    let column = page::column_width(width, 4 + usize::from(has_run));
    let mut views: Vec<View> = Vec::new();
    views.extend(banner(page, env, engine, width, cx));
    let mut cards: Vec<(View, usize)> = Vec::new();
    cards.extend(run_card(page, env, engine, column, cx).map(|card| (card, 2)));
    cards.push(weighed(now_section(page, env, engine, column, cx)));
    cards.push(weighed(watched_section(page, env, engine, column, cx)));
    cards.push(weighed(signatures_section(env, engine, column, cx)));
    cards.push(weighed(history_section(env, engine, column, cx)));
    views.push(page::cards("barita-av-scan", width, cards));
    if let Some(n) = engine.unwatched.filter(|n| *n > 0) {
        views.push(note("unwatched", "info", &words::unwatched(n), width, cx));
    }
    if let Some(n) = engine.dropped.filter(|n| *n > 0) {
        views.push(note("dropped", "info", &words::dropped(n), width, cx));
    }
    views.push(note("closing", "info", words::CLOSING, width, cx));
    page::stack("barita-av-scan", width, views)
}
