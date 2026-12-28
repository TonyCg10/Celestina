//! The "En vivo" page (CEL-D-049): a row for everything still running, in the
//! Island, in the bar or hidden, with its buttons. The rows that do not fit
//! the surface are counted, not built.

use celestina_app::ViewCx;
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::live::{Activity, Kind, Place, Places};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, Key, Plate, View};

use super::{note_list, PageCx, PageView};
use crate::{
    copy,
    island::{
        live::view::{action_button, kind_icon, progress_bar},
        state::PAGE_SIZE,
        view::{centred, chrome_height, text_style},
    },
};

/// The "En vivo" page.
#[derive(Clone, Copy, Debug)]
pub struct LivePage;

/// What the page lists.
#[derive(Clone, Copy, Debug)]
pub struct LivePanel<'a> {
    /// Everything running, wherever it shows; none while the session is
    /// locked.
    pub activities: &'a [Activity],
    pub places: Places,
}

/// The panel with nothing running.
#[cfg(test)]
pub fn nothing() -> LivePanel<'static> {
    LivePanel {
        activities: &[],
        places: Places::default(),
    }
}

/// The part of the row of activity `id` that opens its source.
#[must_use]
pub fn open_key(id: u64) -> Key {
    Key::indexed("live-row-open", id)
}

/// Whether a row of `kind` has a source to open: the player's page, the
/// Bluetooth page, Selenita or the kept windows.
#[must_use]
pub fn opens(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Music | Kind::Recording | Kind::Transfer | Kind::Windows
    )
}

/// The activities in the order the rows take: by kind, then by age.
fn ordered(activities: &[Activity]) -> Vec<&Activity> {
    let mut list: Vec<&Activity> = activities.iter().collect();
    list.sort_by_key(|a| (a.kind, a.started_ms, a.id));
    list
}

fn row_height(theme: &Theme, activity: &Activity) -> f32 {
    let bar = activity
        .progress
        .map_or(0.0, |_| theme.spacing.xs + control::LINEAR_TRACK_HEIGHT);
    theme.row_height + bar
}

fn list_height(theme: &Theme, rows: &[&Activity]) -> f32 {
    let heights: f32 = rows.iter().map(|a| row_height(theme, a)).sum();
    heights + rows.len().saturating_sub(1) as f32 * theme.spacing.sm
}

/// The rows a page of `max_size` shows and how many it leaves out.
fn fitted<'a>(
    theme: &Theme,
    max_size: (f32, f32),
    activities: &'a [Activity],
) -> (Vec<&'a Activity>, usize) {
    let mut rows = ordered(activities);
    let room = max_size.1 - chrome_height(theme);
    if list_height(theme, &rows) <= room {
        return (rows, 0);
    }
    let all = rows.len();
    // The note that counts the rest takes a row's room.
    let room = room - theme.row_height - theme.spacing.sm;
    while !rows.is_empty() && list_height(theme, &rows) > room {
        rows.pop();
    }
    let left = all - rows.len();
    (rows, left)
}

fn place_word(place: Place) -> &'static str {
    match place {
        Place::Island => copy::LIVE_IN_ISLAND,
        Place::Bar => copy::LIVE_IN_BAR,
        Place::Hidden => copy::LIVE_HIDDEN,
    }
}

fn row(activity: &Activity, place: Place, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let under = [activity.detail.as_str(), place_word(place)]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" \u{b7} ");
    let words = |name: &str, text: &str, size: f32, weight: Weight, role: Role| {
        view::text(Key::named(name), text, text_style(size, weight, true, role))
            .elide()
            .min_width(0.0)
    };
    let mut texts = view::col(open_key(activity.id))
        .width(0.0)
        .min_width(0.0)
        .grow()
        .child(words(
            "live-row-title",
            &activity.title,
            theme.type_scale.body,
            Weight::Semibold,
            Role::TextHi,
        ))
        .child(words(
            "live-row-detail",
            &under,
            theme.type_scale.caption,
            Weight::Regular,
            Role::TextLo,
        ));
    if opens(activity.kind) {
        texts = texts
            .radius(theme.radius_md)
            .interactive()
            .focusable()
            .plate(Plate::Piece)
            .label(format!("{}, {under}", activity.title));
    }
    let head = centred(view::row(Key::named("live-row-head")))
        .height(theme.row_height)
        .gap(theme.spacing.sm)
        .child(
            view::icon(
                Key::named("live-row-icon"),
                kind_icon(activity.kind),
                icon::LG,
            )
            .tint(Role::TextHi),
        )
        .child(texts)
        .children(
            activity
                .actions(place)
                .into_iter()
                .map(|action| action_button(activity, action, cx).shrink(0.0)),
        );
    view::col(Key::indexed("live-row", activity.id))
        .gap(theme.spacing.xs)
        .child(head)
        .children(
            activity
                .progress
                .map(|percent| progress_bar(percent, width)),
        )
}

impl PageView for LivePage {
    fn icon(&self) -> &'static str {
        "radio"
    }

    fn title(&self) -> &str {
        copy::PAGE_LIVE
    }

    fn view(&self, cx: &PageCx<'_>) -> View {
        let panel = cx.live;
        if panel.activities.is_empty() {
            return note_list(cx.theme, Key::named("live-rows"), copy::LIVE_EMPTY);
        }
        let (rows, left) = fitted(cx.theme, cx.max_size, panel.activities);
        let width = cx.content_width();
        view::col(Key::named("live-rows"))
            .gap(cx.theme.spacing.sm)
            .children(
                rows.into_iter()
                    .map(|a| row(a, panel.places.get(a.kind), width, cx.controls)),
            )
            .children((left > 0).then(|| {
                note_list(
                    cx.theme,
                    Key::named("live-rows-left"),
                    &copy::live_more_name(left),
                )
            }))
    }

    /// The default size, taller when the rows need it, up to the surface.
    fn wants(&self, cx: &PageCx<'_>) -> (f32, f32) {
        let (rows, left) = fitted(cx.theme, cx.max_size, cx.live.activities);
        let note = if left > 0 {
            cx.theme.row_height + cx.theme.spacing.sm
        } else {
            0.0
        };
        let needed = chrome_height(cx.theme) + list_height(cx.theme, &rows) + note;
        (PAGE_SIZE.0, PAGE_SIZE.1.max(needed))
    }
}

#[cfg(test)]
mod tests {
    use celestina_app_kit::fit::{check_fit, FitFault};
    use celestina_shell::live::Action;

    use super::*;
    use crate::island::{live::view::action_key, pages::at_rest};

    fn activity(id: u64, kind: Kind) -> Activity {
        Activity {
            id,
            kind,
            title: "a rather long name of something that runs.iso".to_owned(),
            detail: "4,1 de 9 GB".to_owned(),
            progress: matches!(kind, Kind::Transfer | Kind::Progress).then_some(45),
            started_ms: id,
            wide: false,
            paused: false,
            ringing: false,
            armed: false,
            ending: false,
            no_bar: false,
        }
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|child| find(child, key))
    }

    fn all() -> Vec<Activity> {
        vec![
            activity(1, Kind::Music),
            activity(2, Kind::Recording),
            activity(3, Kind::Transfer),
            activity(4, Kind::Eject),
        ]
    }

    #[test]
    fn row_actions_follow_place() {
        let mut places = Places::default();
        places.set(Kind::Recording, Place::Bar);
        places.set(Kind::Transfer, Place::Hidden);
        let list = all();
        let theme = Theme::dark();
        at_rest(&theme, |cx| {
            for a in &list {
                let built = row(a, places.get(a.kind), 388.0, cx);
                let wanted = a.actions(places.get(a.kind));
                for action in [
                    Action::PlayPause,
                    Action::Stop,
                    Action::Cancel,
                    Action::Hide,
                    Action::ToBar,
                    Action::ToIsland,
                ] {
                    let button = find(&built, action_key(a.id, action));
                    assert_eq!(button.is_some(), wanted.contains(&action), "{action:?}");
                    if let Some(button) = button {
                        assert!(button.focusable && button.label.is_some());
                    }
                }
                let open = find(&built, open_key(a.id)).expect("the texts");
                assert_eq!(open.focusable, opens(a.kind));
            }
        });
    }

    #[test]
    fn the_rows_that_do_not_fit_are_counted() {
        let theme = Theme::dark();
        let many: Vec<Activity> = (1..=30).map(|id| activity(id, Kind::Progress)).collect();
        let max = (744.0, 544.0);
        let (rows, left) = fitted(&theme, max, &many);
        assert!(!rows.is_empty() && left > 0);
        assert_eq!(rows.len() + left, 30);
        assert!(list_height(&theme, &rows) <= max.1 - chrome_height(&theme));
    }

    #[test]
    fn the_page_fits() {
        let list = all();
        let build = |theme: &Theme, size: (f32, f32)| {
            at_rest(theme, |controls| {
                let width = PAGE_SIZE.0 - 2.0 * theme.spacing.lg;
                let places = Places::default();
                view::col(Key::named("root"))
                    .size(size.0, size.1)
                    .padding(theme.spacing.xl)
                    .child(
                        view::col(Key::named("page"))
                            .width(width)
                            .gap(theme.spacing.sm)
                            .children(
                                list.iter()
                                    .map(|a| row(a, places.get(a.kind), width, controls)),
                            ),
                    )
            })
        };
        let mut faults = check_fit(&build, (440.0, 560.0));
        // The page is the Island's, as wide as the Island page on any output:
        // the room beside it is the wallpaper, not an empty side of a window.
        faults.retain(|fault| !matches!(fault, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
        assert_eq!(faults, vec![]);
    }
}
