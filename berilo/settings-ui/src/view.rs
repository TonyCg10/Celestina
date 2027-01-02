//! The page as drawn: the sections at the left under the search field, and the shown one or what the search found, with the summary of lowered protections.

use berilo_settings::{fold, lowered, Kind, Refused, Section, Setting, Settings, Value, ALL};
use celestina_app::{
    controls::{
        button, card, check_capsule, icon_button, row, section_label, select, text_field,
        ButtonKind, Label, RowState,
    },
    page, scroll_area, Key, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, View};

use crate::{
    at, k_found, k_nav, k_reset, k_reset_all, k_restore, k_row, k_scroll, k_search, k_tab,
    label_of, Facts, Page, Slot, Texts, SEARCH,
};

// Token candidates: the approved preview's measures.
const LIST_WIDTH: f32 = 168.0;
const PAGE_TOP: f32 = 28.0;
const PAGE_GAP: f32 = 16.0;
const PAGE_BOTTOM: f32 = 28.0;
const TITLE_SIZE: f32 = 19.0;
const SEARCH_ROW: f32 = 40.0;
const TITLE_ROW: f32 = 44.0;
/// Under this content width a row's control goes below its text.
const NARROW: f32 = 460.0;
/// The room a control at a row's end is given beside the text.
const CONTROL_ROOM: f32 = 230.0;
/// Icon, card inset, row padding and gaps around a row's text.
const ROW_CHROME: f32 = 62.0;

/// What the window draws with the registry's rows.
#[derive(Default)]
pub struct Extras {
    /// In place of the section's title.
    pub head: Option<View>,
    /// Cards after the registry's.
    pub cards: Vec<View>,
    /// Rows drawn above the registry's in the card of that group.
    pub rows: Vec<(usize, View)>,
}

pub(crate) fn style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

fn centred(mut node: View) -> View {
    node.style.align_items = taffy::AlignItems::CENTER;
    node
}

fn capped(mut node: View, width: f32) -> View {
    node.style.max_size.width = taffy::LengthPercentageAuto::length(width);
    node.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    node
}

fn note_of<'a>(id: &str, static_note: &'a str, facts: &'a Facts) -> &'a str {
    facts
        .notes
        .iter()
        .find(|(n, _)| *n == id)
        .map_or(static_note, |(_, text)| text)
}

fn control(
    i: usize,
    setting: &Setting,
    settings: &Settings,
    texts: &Texts,
    (facts, page): (&Facts, &Page),
    cx: &ViewCx<'_>,
) -> View {
    let key = k_row(i);
    let enabled = !facts.disabled.contains(&setting.id);
    let words = texts.of(setting.id);
    match setting.kind {
        Kind::Switch => {
            let on = setting.value(settings) == Some(Value::Switch(true));
            check_capsule(key, on, enabled, cx)
        }
        Kind::Live(id) => {
            let on = facts.live.iter().any(|(l, on)| *l == id && *on);
            check_capsule(key, on, enabled, cx)
        }
        Kind::Choice { .. } | Kind::Engine | Kind::Language => {
            let label = setting
                .value(settings)
                .map_or_else(String::new, |v| label_of(setting, &v, settings, texts));
            select(key, &label, enabled, cx)
        }
        Kind::Action(_) => {
            let label = words.and_then(|w| w.options.first()).copied().unwrap_or("");
            button(key, label, ButtonKind::Normal, enabled, cx)
        }
        Kind::Shortcut(id) => {
            let caps = texts.keys.caps(settings.combo(id));
            let own = settings.combo(id) == Some(id.factory());
            recorder(i, Slot::Keys(id), (caps, own), texts, page, cx)
        }
        Kind::VideoKey(video) => {
            let to = settings.video_key(video);
            let cap = to.map_or_else(
                || texts.keys.none.to_owned(),
                |c| c.to_uppercase().collect(),
            );
            let own = to == Some(video.factory());
            recorder(i, Slot::Video(video), (vec![cap], own), texts, page, cx)
        }
    }
}

/// The key caps of a row that records, and the button that gives it its
/// factory key back when it has another.
fn recorder(
    i: usize,
    slot: Slot,
    (caps, own): (Vec<String>, bool),
    texts: &Texts,
    page: &Page,
    cx: &ViewCx<'_>,
) -> View {
    let caps = if page.recording == Some(slot) {
        vec![texts.recording.to_owned()]
    } else {
        caps
    };
    let label = texts.of(ALL[i].id).map_or("", |w| w.title);
    let mut chips = centred(view::row(k_row(i)))
        .gap(cx.theme.spacing.xs)
        .padding_xy(6.0, 0.0) // style: allow off the spacing ladder
        .height(cx.theme.metrics.control)
        .radius(14.0) // style: allow fixed geometry
        .fill(Role::ControlFill)
        .label(label.to_owned())
        .interactive()
        .focusable();
    for (n, cap) in caps.iter().enumerate() {
        let part = Key::indexed("settings-cap", (i * 8 + n) as u64);
        chips = chips.child(
            view::row(part)
                .padding_xy(cx.theme.spacing.sm, 2.0) // style: allow off the spacing ladder
                .radius(7.0) // style: allow fixed geometry
                .fill(Role::ControlHover)
                .child(view::text(
                    Key::indexed("settings-cap-text", (i * 8 + n) as u64),
                    cap,
                    style(cx.theme.type_scale.caption, Weight::Regular, Role::TextHi),
                )),
        );
    }
    if own {
        return chips;
    }
    let reset = icon_button(k_reset(i), "rotate-ccw", Label::new(texts.reset), true, cx);
    centred(view::row(Key::indexed("settings-keys", i as u64)))
        .gap(6.0) // style: allow off the spacing ladder
        .child(reset)
        .child(chips)
}

/// One row: icon, title, note, the risk line of a lowered value, and the
/// control. `within` is the section a search result names.
fn setting_row(
    i: usize,
    setting: &Setting,
    within: Option<&str>,
    width: f32,
    (settings, texts, facts, page): (&Settings, &Texts, &Facts, &Page),
    cx: &ViewCx<'_>,
) -> View {
    let scale = &cx.theme.type_scale;
    let narrow = width < NARROW;
    let room = (width - ROW_CHROME - if narrow { 0.0 } else { CONTROL_ROOM }).max(80.0);
    let part = |name: &str| Key::indexed(name, i as u64);
    let words = texts.of(setting.id);
    let own = facts.titles.iter().find(|(id, _)| *id == setting.id);
    let title = own.map_or_else(|| words.map_or(setting.id, |w| w.title), |(_, t)| *t);
    let note = note_of(setting.id, words.map_or("", |w| w.note), facts);
    let note = match within {
        Some(section) if note.is_empty() => section.to_owned(),
        Some(section) => format!("{section} \u{b7} {note}"),
        None => note.to_owned(),
    };
    let mut text = capped(view::col(part("settings-text")), room).grow().child(
        view::text(
            part("settings-row-title"),
            title,
            style(scale.body, Weight::Regular, Role::TextHi),
        )
        .max_width(room),
    );
    if !note.is_empty() {
        text = text.child(
            view::text(
                part("settings-note"),
                &note,
                style(scale.caption, Weight::Regular, Role::TextLo),
            )
            .max_width(room),
        );
    }
    let risk = setting
        .value(settings)
        .filter(|v| setting.lowers(v))
        .and_then(|v| {
            let at = Setting::index(&v);
            words?.risks.iter().find(|(o, _)| *o == at).map(|(_, t)| *t)
        });
    if let Some(risk) = risk {
        text = text.child(
            centred(view::row(part("settings-risk")))
                .gap(5.0) // style: allow off the spacing ladder
                .child(
                    view::icon(part("settings-risk-icon"), "circle-alert", 13.0)
                        .tint(Role::Warning),
                )
                .child(
                    view::text(
                        part("settings-risk-text"),
                        risk,
                        style(scale.caption, Weight::Regular, Role::Warning),
                    )
                    .max_width(room - 18.0), // style: allow fixed geometry
                ),
        );
    }
    let refusal = page.refused.and_then(|(slot, why)| {
        let mine = match slot {
            Slot::Keys(id) => setting.kind == Kind::Shortcut(id),
            Slot::Video(key) => setting.kind == Kind::VideoKey(key),
        };
        mine.then(|| match why {
            Refused::Reserved => texts.reserved_key.to_owned(),
            Refused::Unusable if matches!(slot, Slot::Video(_)) => {
                texts.unusable_video_key.to_owned()
            }
            Refused::Unusable => texts.unusable_key.to_owned(),
            Refused::Taken(other) => {
                let row = ALL.iter().find(|s| s.kind == Kind::Shortcut(other));
                let name = row.and_then(|s| texts.of(s.id)).map_or("", |w| w.title);
                (texts.taken_key)(name)
            }
            Refused::TakenVideo(other) => {
                let name = texts.of(other.id()).map_or("", |w| w.title);
                (texts.taken_key)(name)
            }
        })
    });
    if let Some(refusal) = refusal {
        text = text.child(
            view::text(
                part("settings-refusal"),
                &refusal,
                style(scale.caption, Weight::Regular, Role::Warning),
            )
            .max_width(room),
        );
    }
    let end = control(i, setting, settings, texts, (facts, page), cx);
    let icon = view::icon(part("settings-icon"), setting.icon, 20.0).tint(Role::TextHi);
    let body = if narrow {
        let mut body = capped(view::col(part("settings-body")), room)
            .grow()
            .gap(cx.theme.spacing.xs);
        body = body
            .child(text)
            .child(view::row(part("settings-end")).child(end));
        body
    } else {
        centred(view::row(part("settings-body")))
            .grow()
            .gap(10.0) // style: allow off the spacing ladder
            .child(text)
            .child(end)
    };
    let mut line = centred(view::row(part("settings-line")))
        .padding_xy(cx.theme.spacing.sm, 6.0) // style: allow off the spacing ladder
        .gap(10.0) // style: allow off the spacing ladder
        .child(icon)
        .child(body);
    line.style.min_size.height = taffy::LengthPercentageAuto::length(44.0); // style: allow fixed geometry
    line
}

/// The place of the search's card, apart from those of a section.
const RESULTS: usize = usize::MAX;

fn group(at: usize, label: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    let key = Key::indexed("settings-group", at as u64);
    let head = Key::indexed("settings-group-label", at as u64);
    let mut children = vec![section_label(head, label, cx)];
    children.extend(rows);
    card(key, children, cx)
}

fn visible(setting: &Setting, facts: &Facts) -> bool {
    !facts.hidden.contains(&setting.id)
}

/// The cards of the shown section, each with its row count, and the button
/// under them (a bare button is no card). `extra` cards will join the columns,
/// and `over` rows head the card of their group.
fn section_cards(
    page: &Page,
    width: f32,
    (extra, mut over): (usize, Vec<(usize, View)>),
    settings: &Settings,
    texts: &Texts,
    facts: &Facts,
    cx: &ViewCx<'_>,
) -> (Vec<(View, usize)>, Option<View>) {
    let section = page.section;
    let Some(words) = texts.sections.get(at(section)) else {
        return (Vec::new(), None);
    };
    let groups: Vec<(usize, &str, Vec<usize>)> = words
        .groups
        .iter()
        .enumerate()
        .map(|(g, label)| {
            let rows = ALL
                .iter()
                .enumerate()
                .filter(|(_, s)| s.section == section && s.group == g && visible(s, facts))
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            let own = facts
                .groups
                .iter()
                .find(|(s, i, _)| (*s, *i) == (section, g));
            (g, own.map_or(*label, |(_, _, own)| own.as_str()), rows)
        })
        .filter(|(g, _, rows)| !rows.is_empty() || over.iter().any(|(at, _)| at == g))
        .collect();
    // A row is as wide as the column its card is in.
    let row_width = page::column_width(width, groups.len() + extra);
    let cards = groups
        .into_iter()
        .map(|(g, label, rows)| {
            let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut over)
                .into_iter()
                .partition(|(at, _)| *at == g);
            over = rest;
            let mut all: Vec<View> = mine.into_iter().map(|(_, row)| row).collect();
            all.extend(rows.into_iter().map(|i| {
                let args = (settings, texts, facts, page);
                setting_row(i, &ALL[i], None, row_width, args, cx)
            }));
            let weight = all.len();
            (group(g, label, all, cx), weight)
        })
        .collect();
    let changed_keys =
        !settings.shortcuts.is_empty() || settings.video_binds != Settings::default().video_binds;
    let reset = (section == Section::Shortcuts && changed_keys).then(|| {
        let all = button(k_reset_all(), texts.reset_all, ButtonKind::Normal, true, cx);
        view::row(Key::named("settings-reset-row")).child(all)
    });
    (cards, reset)
}

/// The rows whose title, note or options hold the search, as [`ALL`] indices.
pub(crate) fn matches(
    query: &str,
    settings: &Settings,
    texts: &Texts,
    facts: &Facts,
) -> Vec<usize> {
    let needle = fold(query);
    ALL.iter()
        .enumerate()
        .filter(|(_, s)| {
            let Some(w) = texts.of(s.id).filter(|_| visible(s, facts)) else {
                return false;
            };
            let own = matches!(s.kind, Kind::Engine)
                .then(|| settings.own_engines.iter().map(|e| e.name.as_str()))
                .into_iter()
                .flatten();
            let house = matches!(s.kind, Kind::Engine)
                .then(|| texts.engines.iter().map(|(_, n)| *n))
                .into_iter()
                .flatten();
            let all: Vec<&str> = [w.title, note_of(s.id, w.note, facts)]
                .into_iter()
                .chain(w.options.iter().copied())
                .chain(house)
                .chain(own)
                .collect();
            fold(&all.join(" ")).contains(&needle)
        })
        .map(|(i, _)| i)
        .collect()
}

fn found_cards(
    page: &Page,
    width: f32,
    settings: &Settings,
    texts: &Texts,
    facts: &Facts,
    cx: &ViewCx<'_>,
) -> View {
    let found = matches(&page.query, settings, texts, facts);
    if found.is_empty() {
        let text = view::text(
            Key::named("settings-none"),
            &(texts.none)(&page.query),
            style(cx.theme.type_scale.body, Weight::Regular, Role::TextLo),
        )
        .max_width((width - 48.0).max(80.0)); // style: allow fixed geometry
        return card(
            Key::named("settings-none-card"),
            vec![view::row(Key::named("settings-none-row"))
                .padding(cx.theme.spacing.lg)
                .child(text)],
            cx,
        );
    }
    let rows = found
        .iter()
        .map(|i| {
            let setting = &ALL[*i];
            let section = texts.sections.get(at(setting.section)).map(|s| s.title);
            setting_row(
                *i,
                setting,
                section,
                width,
                (settings, texts, facts, page),
                cx,
            )
        })
        .collect();
    group(RESULTS, &(texts.found)(found.len()), rows, cx)
}

fn summary(count: usize, width: f32, texts: &Texts, cx: &ViewCx<'_>) -> View {
    let text = view::text(
        Key::named("settings-summary-text"),
        &(texts.lowered)(count),
        style(
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::Warning,
        ),
    )
    .grow();
    let lead = centred(view::row(Key::named("settings-summary-lead")))
        .gap(10.0) // style: allow off the spacing ladder
        .grow()
        .child(
            view::icon(Key::named("settings-summary-icon"), "circle-alert", 18.0)
                .tint(Role::Warning),
        )
        .child(text);
    let restore = button(k_restore(), texts.restore, ButtonKind::Normal, true, cx);
    let node = if width < NARROW {
        view::col(Key::named("settings-summary"))
            .gap(6.0) // style: allow off the spacing ladder
            .child(lead)
            .child(view::row(Key::named("settings-summary-end")).child(restore))
    } else {
        centred(view::row(Key::named("settings-summary")))
            .gap(10.0) // style: allow off the spacing ladder
            .child(lead)
            .child(restore)
    };
    node.padding_xy(cx.theme.spacing.md, cx.theme.spacing.sm)
        .radius(14.0) // style: allow fixed geometry
        .fill(Role::ControlFill)
}

fn nav(page: &Page, height: f32, settings: &Settings, texts: &Texts, cx: &ViewCx<'_>) -> View {
    let low = lowered(settings);
    let mut list = view::col(Key::named("settings-list")).gap(2.0); // style: allow off the spacing ladder
    for (i, section) in Section::ALL.iter().enumerate() {
        let Some(words) = texts.sections.get(i) else {
            continue;
        };
        let part = |name: &str| Key::indexed(name, i as u64);
        let mut children = vec![
            view::icon(part("settings-tab-icon"), words.icon, 20.0).tint(Role::TextHi),
            view::text(
                part("settings-tab-title"),
                words.title,
                style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
            )
            .grow(),
        ];
        if low.iter().any(|s| s.section == *section) {
            children.push(
                view::row(part("settings-dot"))
                    .size(7.0, 7.0) // style: allow fixed geometry
                    .radius(3.5) // style: allow fixed geometry
                    .fill(Role::Warning),
            );
        }
        let tab = row(k_tab(i), children, RowState::Control, cx);
        list = list.child(if page.query.is_empty() && *section == page.section {
            crate::current(tab, cx.theme.radius_md)
        } else {
            tab
        });
    }
    let field = text_field(k_search(), SEARCH, texts.search, None, true, cx);
    view::col(Key::named("settings-side"))
        .width(LIST_WIDTH)
        .gap(8.0) // style: allow paired with SEARCH_ROW
        .child(field)
        .child(scroll_area(
            k_nav(),
            &page.nav,
            (height - SEARCH_ROW).max(0.0),
            list.padding_sides(0.0, 0.0, cx.theme.spacing.sm),
        ))
}

/// The page in a room of `size`, on the window's canvas.
pub fn view(
    page: &Page,
    settings: &Settings,
    texts: &Texts,
    facts: &Facts,
    extras: Extras,
    size: (f32, f32),
    cx: &ViewCx<'_>,
) -> View {
    let height = (size.1 - PAGE_TOP).max(0.0);
    let width = (size.0 - LIST_WIDTH - 3.0 * PAGE_GAP).max(0.0);
    let searching = !page.query.is_empty();
    let title = match extras.head {
        Some(head) if !searching => head,
        _ => {
            let title = if searching {
                texts.results
            } else {
                texts.sections.get(at(page.section)).map_or("", |s| s.title)
            };
            view::text(
                Key::named("settings-title"),
                title,
                style(TITLE_SIZE, Weight::Regular, Role::TextHi),
            )
        }
    };
    // The summary and a bare button go above and below the cards, full width.
    let mut parts = Vec::new();
    let count = lowered(settings).len();
    if count > 0 {
        parts.push(summary(count, width, texts, cx));
    }
    if searching {
        parts.push(found_cards(page, width, settings, texts, facts, cx));
    } else {
        let (mut cards, reset) = section_cards(
            page,
            width,
            (extras.cards.len(), extras.rows),
            settings,
            texts,
            facts,
            cx,
        );
        // The window's own cards: their rows are worth about three.
        cards.extend(extras.cards.into_iter().map(|card| (card, 3)));
        parts.push(page::cards("settings", width, cards));
        parts.extend(reset);
    }
    let content = page::stack("settings", width, parts);
    let (key, scroll) = if searching {
        (k_found(), &page.found)
    } else {
        (k_scroll(page.section), &page.scrolls[at(page.section)])
    };
    let area = view::col(Key::named("settings-content-area"))
        .width(width)
        .gap(12.0) // style: allow paired with TITLE_ROW
        .child(title)
        .child(scroll_area(
            key,
            scroll,
            (height - TITLE_ROW).max(0.0),
            content.padding_sides(0.0, 0.0, PAGE_BOTTOM),
        ));
    let columns = view::row(Key::named("settings-columns"))
        .gap(PAGE_GAP)
        .child(nav(page, height, settings, texts, cx))
        .child(area);
    let mut outer = view::row(Key::named("settings-page"))
        .grow()
        .fill(Role::Canvas)
        .padding_sides(PAGE_TOP, PAGE_GAP, 0.0);
    outer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    outer.style.justify_content = taffy::JustifyContent::CENTER;
    outer.style.align_items = taffy::AlignItems::START;
    outer.child(columns)
}
