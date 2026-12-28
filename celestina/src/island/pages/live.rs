//! The "En vivo" page (CEL-D-049): a row for everything still running, in the
//! Island, in the bar or hidden, with its buttons. Every row is built; what
//! does not fit scrolls.

use celestina_app::ViewCx;
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::live::{Activity, Kind, Place, Places};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, Justify, Key, Plate, View};

use super::{note_list, PageCx, PageView};
use crate::{
    copy,
    island::{
        live::view::{action_button, activity_icon, progress_bar},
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
    /// The one activity a sheet opened from its capsule shows; `None` lists
    /// them all.
    pub only: Option<u64>,
}

impl LivePanel<'_> {
    /// The activities this panel lists.
    pub(in crate::island) fn listed(&self) -> Vec<&Activity> {
        self.activities
            .iter()
            .filter(|a| self.only.is_none_or(|id| a.id == id))
            .collect()
    }
}

/// The panel with nothing running.
#[cfg(test)]
pub fn nothing() -> LivePanel<'static> {
    LivePanel {
        activities: &[],
        places: Places::default(),
        only: None,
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

/// Lines `text` takes at `size` in `width`: a guess of 0.55 em a character,
/// for the Island page's height (a sheet is measured by its built view).
fn lines(text: &str, size: f32, width: f32) -> f32 {
    let wide = text.chars().count() as f32 * size * 0.55;
    (wide / width.max(1.0)).ceil().max(1.0)
}

/// The height of a row drawn in `width`: its head with the title and detail
/// broken into lines, the line of progress and the percent, and the buttons.
fn ordered_refs(mut list: Vec<&Activity>) -> Vec<&Activity> {
    list.sort_by_key(|a| (a.kind, a.started_ms, a.id));
    list
}

fn row_height(theme: &Theme, activity: &Activity, places: &Places, width: f32) -> f32 {
    let text_w = width - icon::LG - theme.spacing.sm;
    let under = under_text(activity, places);
    let line = |size: f32| (size * 1.25).max(16.0).floor();
    let words = lines(&activity.title, theme.type_scale.body, text_w) * line(theme.type_scale.body)
        + lines(&under, theme.type_scale.caption, text_w) * line(theme.type_scale.caption);
    let head = words.max(icon::LG);
    let mut height = head;
    if activity.progress.is_some() {
        height += theme.spacing.xs + control::LINEAR_TRACK_HEIGHT + theme.spacing.xs + FOOT_H;
    }
    if !activity.actions(places.get(activity.kind)).is_empty() {
        height += theme.spacing.xs + theme.control.capsule_height;
    }
    height
}

fn list_height(theme: &Theme, rows: &[&Activity], places: &Places, width: f32) -> f32 {
    let heights: f32 = rows
        .iter()
        .map(|a| row_height(theme, a, places, width))
        .sum();
    heights + rows.len().saturating_sub(1) as f32 * theme.spacing.sm
}

/// The height of every row of `activities` drawn in `width` with its gaps:
/// what the page scrolls when its body is shorter.
pub fn content_height(theme: &Theme, activities: &[Activity], places: &Places, width: f32) -> f32 {
    list_height(theme, &ordered(activities), places, width)
}

/// The height of the percent under the line.
const FOOT_H: f32 = 16.0;

fn place_word(place: Place) -> &'static str {
    match place {
        Place::Island => copy::LIVE_IN_ISLAND,
        Place::Bar => copy::LIVE_IN_BAR,
        Place::Hidden => copy::LIVE_HIDDEN,
    }
}

fn under_text(activity: &Activity, places: &Places) -> String {
    [
        activity.detail.as_str(),
        place_word(activity.shown_at(places)),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" \u{b7} ")
}

/// A row: the icon with the title and detail whole, the line and the
/// percent, then the buttons under them at the right.
fn row(activity: &Activity, places: &Places, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let under = under_text(activity, places);
    let words = |name: &str, text: &str, size: f32, weight: Weight, role: Role| {
        view::text(Key::named(name), text, text_style(size, weight, true, role)).min_width(0.0)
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
        .gap(theme.spacing.sm)
        .child(activity_icon(
            Key::named("live-row-icon"),
            activity,
            icon::LG,
        ))
        .child(texts);
    let buttons = activity.actions(places.get(activity.kind));
    view::col(Key::indexed("live-row", activity.id))
        .gap(theme.spacing.xs)
        .child(head)
        .children(activity.progress.map(|percent| {
            view::col(Key::named("live-row-progress"))
                .gap(theme.spacing.xs)
                .child(progress_bar(percent, width))
                .child(view::text(
                    Key::named("live-row-percent"),
                    &copy::osd_percent(percent.min(100)),
                    text_style(
                        theme.type_scale.caption,
                        Weight::Regular,
                        true,
                        Role::TextLo,
                    ),
                ))
        }))
        .children((!buttons.is_empty()).then(|| {
            view::row(Key::named("live-row-buttons"))
                .justify(Justify::End)
                .gap(theme.spacing.sm)
                .children(
                    buttons
                        .into_iter()
                        .map(|action| action_button(activity, action, cx).shrink(0.0)),
                )
        }))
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
        let listed = panel.listed();
        if listed.is_empty() {
            return note_list(cx.theme, Key::named("live-rows"), copy::LIVE_EMPTY);
        }
        let width = cx.content_width();
        view::col(Key::named("live-rows"))
            .gap(cx.theme.spacing.sm)
            .children(
                ordered_refs(listed)
                    .into_iter()
                    .map(|a| row(a, &panel.places, width, cx.controls)),
            )
    }

    /// The default size, taller when the rows need it, up to the surface.
    fn wants(&self, cx: &PageCx<'_>) -> (f32, f32) {
        let width = cx.content_width();
        let rows = ordered_refs(cx.live.listed());
        let needed = chrome_height(cx.theme) + list_height(cx.theme, &rows, &cx.live.places, width);
        (PAGE_SIZE.0, needed.min(cx.max_size.1).max(PAGE_SIZE.1))
    }

    fn sheet_width(&self) -> Option<f32> {
        Some(crate::widths::SHEET_ACTIVITY)
    }
}

#[cfg(test)]
mod tests {
    use celestina_app_kit::fit::{check_fit, FitFault};
    use celestina_shell::live::Action;
    use celestina_ui::{TextFit, ViewKind};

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
            no_room: false,
            no_window: false,
            no_phone: false,
            no_scan: false,
            quiet: false,
            buttons: Vec::new(),
            icon: Default::default(),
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
                let built = row(a, &places, 388.0, cx);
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

    fn long_one() -> Vec<Activity> {
        let mut long = activity(5, Kind::Progress);
        long.title = "Copying 214 files to an external disk with a very long name".to_owned();
        long.detail = "Holidays 2026/Clip 1.mp4, 12 min left, 4.1 of 9 GB".to_owned();
        long.buttons = ["Pause", "A label as long as they get"]
            .map(|label| celestina_shell::live::NoticeButton {
                label: label.to_owned(),
                verb: None,
            })
            .into();
        vec![long]
    }

    #[test]
    fn the_title_wraps_and_is_whole() {
        let long = long_one();
        at_rest(&Theme::dark(), |cx| {
            let built = row(&long[0], &Places::default(), 488.0, cx);
            for name in ["live-row-title", "live-row-detail"] {
                let text = find(&built, Key::named(name)).expect(name);
                assert!(
                    matches!(&text.kind, ViewKind::Text { fit, .. } if *fit != TextFit::End),
                    "{name} is not cut"
                );
            }
        });
    }

    #[test]
    fn a_capsule_opens_only_its_activity() {
        let list = all();
        let panel = |only| LivePanel {
            activities: &list,
            places: Places::default(),
            only,
        };
        assert_eq!(panel(None).listed().len(), 4);
        assert_eq!(
            panel(Some(3))
                .listed()
                .iter()
                .map(|a| a.id)
                .collect::<Vec<_>>(),
            [3]
        );
        assert_eq!(LivePage.sheet_width(), Some(crate::widths::SHEET_ACTIVITY));
    }

    #[test]
    fn the_page_fits() {
        let list = long_one();
        let build = |theme: &Theme, size: (f32, f32)| {
            at_rest(theme, |controls| {
                let width = crate::widths::SHEET_ACTIVITY - 2.0 * theme.spacing.lg;
                let places = Places::default();
                view::col(Key::named("root"))
                    .size(size.0, size.1)
                    .padding(theme.spacing.xl)
                    .child(
                        view::col(Key::named("page"))
                            .width(width)
                            .gap(theme.spacing.sm)
                            .children(list.iter().map(|a| row(a, &places, width, controls))),
                    )
            })
        };
        let mut faults = check_fit(&build, (620.0, 560.0));
        // The sheet is as wide as its rows need.
        faults.retain(|fault| !matches!(fault, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
        assert_eq!(faults, vec![]);
    }
}
