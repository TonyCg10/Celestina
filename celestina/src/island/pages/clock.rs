//! The Clock page (CEL-2-K): the month calendar, Monday first, with buttons
//! to the previous month, back to today and to the next one, and below it the
//! weather: the reading and, when the service gave one, the next three days;
//! or a line that says no place is set, or that the place has no fresh
//! reading. The seconds clock is the title row's, as for every page.
//!
//! The page only describes. Which month it shows is the Island's state (an
//! offset from the current month, reset when the page closes); a click or
//! Enter on a button is turned into a [`Step`] by [`month_step`].

use celestina_app::controls::{button, ButtonKind};
use celestina_paint::{Role, Weight};
use celestina_shell::{calendar::Month, glance::Today, weather::Day};
use celestina_tokens::generated::control;
use celestina_ui::{view, Key, View};
use taffy::JustifyContent;

use super::{note_list, place, PageCx, PageView};
use crate::{
    copy,
    island::{
        clock as wall_clock,
        header::{round_button, Round},
        state::PAGE_SIZE,
        view::{centred, chrome_height, text_style},
    },
    pieces::weather::condition_icon,
    providers::weather::{Conditions, WeatherReading},
};

/// The furthest the calendar goes from the current month, either way
/// (a hundred years).
pub const MAX_OFFSET: i32 = 1200;
/// A day cell's height, logical px.
const CELL_H: f32 = 24.0;
/// The weekday header's height.
const HEADER_H: f32 = 18.0;
/// The longest place label the weather block's caption shows.
const PLACE_LABEL_CHARS: usize = 20;
/// The weather block's height: a line and a caption.
const WEATHER_H: f32 = 36.0;
/// A weather icon's size, the capsule's.
const WEATHER_ICON: f32 = crate::island::view::WEATHER_ICON;
/// The hairline over the forecast.
const FORECAST_RULE_H: f32 = 1.0;
/// The forecast's row of days.
const FORECAST_ROW_H: f32 = 20.0;
/// The weeks the grid always has, so the page keeps its size across months.
const WEEKS: usize = 6;

/// What a button of the page asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Previous,
    Today,
    Next,
}

impl Step {
    /// The offset after this step from `offset`, never beyond
    /// [`MAX_OFFSET`] either way.
    #[must_use]
    pub fn apply(self, offset: i32) -> i32 {
        match self {
            Step::Previous => offset.saturating_sub(1),
            Step::Today => 0,
            Step::Next => offset.saturating_add(1),
        }
        .clamp(-MAX_OFFSET, MAX_OFFSET)
    }
}

/// The Previous button.
#[must_use]
pub fn previous_key() -> Key {
    Key::named("clock-previous")
}

/// The Today button.
#[must_use]
pub fn today_key() -> Key {
    Key::named("clock-today")
}

/// The Next button.
#[must_use]
pub fn next_key() -> Key {
    Key::named("clock-next")
}

/// The step a click or Enter on `key` asks for, if it is one of the page's
/// buttons.
#[must_use]
pub fn month_step(key: Key) -> Option<Step> {
    if key == previous_key() {
        Some(Step::Previous)
    } else if key == today_key() {
        Some(Step::Today)
    } else if key == next_key() {
        Some(Step::Next)
    } else {
        None
    }
}

/// The month `offset` months from the one `today` is in; `None` only for a
/// year so far out that it is not a calendar year.
#[must_use]
pub fn shown_month(today: Today, offset: i32) -> Option<Month> {
    let index = i64::from(today.year) * 12 + i64::from(today.month) - 1 + i64::from(offset);
    let year = i32::try_from(index.div_euclid(12)).ok()?;
    let month = u8::try_from(index.rem_euclid(12) + 1).ok()?;
    Month::new(year, month)
}

/// The Clock page's width as a capsule sheet, logical px (the approved
/// preview's).
const SHEET_W: f32 = crate::widths::SHEET_PAGE;

/// The width of one day cell on a page of the default width.
fn cell_width(cx: &PageCx<'_>) -> f32 {
    cx.content_width() / 7.0
}

/// The Clock page.
#[derive(Clone, Copy, Debug)]
pub struct Clock;

impl PageView for Clock {
    fn icon(&self) -> &'static str {
        "calendar"
    }

    fn title(&self) -> &str {
        copy::PAGE_CLOCK
    }

    fn view(&self, cx: &PageCx<'_>) -> View {
        if let Some(picker) = cx.places {
            return place::view(cx, picker);
        }
        let Some(month) = cx
            .today
            .and_then(|today| shown_month(today, cx.month_offset))
        else {
            return view::col(Key::named("clock")).child(note_list(
                cx.theme,
                Key::named("clock-note"),
                copy::CLOCK_NO_DATE,
            ));
        };
        let mut page = view::col(Key::named("clock"))
            .gap(cx.theme.spacing.sm)
            .child(nav(cx, &month))
            .child(weekday_header(cx))
            .child(grid(cx, &month, today_in(cx, &month)));
        page = page.child(weather(cx));
        if let Some(days) = forecast_of(cx) {
            page = page.child(forecast(cx, &days));
        }
        page
    }

    fn sheet_width(&self) -> Option<f32> {
        Some(SHEET_W)
    }

    /// The default size, taller when the grid and the weather need it.
    fn wants(&self, cx: &PageCx<'_>) -> (f32, f32) {
        if cx.places.is_some() {
            return (
                PAGE_SIZE.0,
                PAGE_SIZE
                    .1
                    .max(chrome_height(cx.theme) + place::content_height(cx)),
            );
        }
        if cx.today.is_none() {
            return PAGE_SIZE;
        }
        let gap = cx.theme.spacing.sm;
        let mut content =
            BUTTON_ROW + HEADER_H + WEEKS as f32 * CELL_H + 2.0 * gap + gap + WEATHER_H;
        if forecast_of(cx).is_some() {
            content += gap + forecast_height(cx);
        }
        (
            PAGE_SIZE.0,
            PAGE_SIZE.1.max(chrome_height(cx.theme) + content),
        )
    }
}

/// The navigation row's height, a little taller than its round buttons.
const BUTTON_ROW: f32 = control::CAPSULE_BUTTON_HEIGHT;

/// The day to highlight: today's, when the shown month is the current one.
fn today_in(cx: &PageCx<'_>, month: &Month) -> Option<u8> {
    cx.today
        .filter(|today| today.year == month.year && today.month == month.month)
        .map(|today| today.day)
}

/// The month title and the three buttons.
fn nav(cx: &PageCx<'_>, month: &Month) -> View {
    let theme = cx.theme;
    centred(view::row(Key::named("clock-nav")))
        .height(BUTTON_ROW)
        .gap(theme.spacing.sm)
        .child(
            view::text(
                Key::named("clock-month"),
                &copy::month_title(month.year, month.month),
                text_style(
                    theme.type_scale.row_title,
                    Weight::Semibold,
                    false,
                    Role::TextHi,
                ),
            )
            .grow(),
        )
        .children(
            [
                (previous_key(), copy::CALENDAR_PREVIOUS, "chevron-left"),
                (today_key(), copy::CALENDAR_TODAY, "calendar"),
                (next_key(), copy::CALENDAR_NEXT, "chevron-right"),
            ]
            .map(|(key, name, icon)| round_button(cx.controls, Round::action(key, name, icon))),
        )
}

/// One cell of the grid: `content` centred in a day's box.
fn cell(cx: &PageCx<'_>, key: Key, height: f32) -> View {
    let mut cell = centred(view::row(key)).size(cell_width(cx), height);
    cell.style.justify_content = JustifyContent::CENTER;
    cell
}

fn weekday_header(cx: &PageCx<'_>) -> View {
    view::row(Key::named("clock-weekdays")).children((0..7u8).map(|weekday| {
        cell(
            cx,
            Key::indexed("clock-weekday", u64::from(weekday)),
            HEADER_H,
        )
        .child(view::text(
            Key::indexed("clock-weekday-label", u64::from(weekday)),
            copy::weekday_initial(weekday),
            text_style(
                cx.theme.type_scale.caption,
                Weight::Semibold,
                false,
                Role::TextLo,
            ),
        ))
    }))
}

/// The six weeks of `month`, `highlight` being the day to mark.
fn grid(cx: &PageCx<'_>, month: &Month, highlight: Option<u8>) -> View {
    let theme = cx.theme;
    view::col(Key::named("clock-grid")).children((0..WEEKS).map(|week| {
        view::row(Key::indexed("clock-week", week as u64)).children((0..7usize).map(move |col| {
            let slot = week * 7 + col;
            let day = slot
                .checked_sub(usize::from(month.leading_blanks))
                .map(|d| d + 1)
                .and_then(|d| u8::try_from(d).ok())
                .filter(|d| *d <= month.days);
            let Some(day) = day else {
                return cell(cx, Key::indexed("clock-blank", slot as u64), CELL_H);
            };
            let is_today = highlight == Some(day);
            let (role, weight) = if is_today {
                (Role::AccentInk, Weight::Semibold)
            } else {
                (Role::TextHi, Weight::Regular)
            };
            let mut day_cell = cell(cx, Key::indexed("clock-day", u64::from(day)), CELL_H);
            if is_today {
                day_cell = day_cell.fill(Role::Accent).radius(theme.radius_md);
            }
            day_cell.child(view::text(
                Key::indexed("clock-day-text", u64::from(day)),
                &day.to_string(),
                text_style(theme.type_scale.body, weight, true, role),
            ))
        }))
    }))
}

/// The days after today, when the place has a reading that carries them.
fn forecast_of(cx: &PageCx<'_>) -> Option<[Day; celestina_shell::weather::FORECAST_DAYS]> {
    cx.weather?.current?.forecast
}

/// The forecast block's height: the hairline, its space and the row of days.
fn forecast_height(cx: &PageCx<'_>) -> f32 {
    FORECAST_RULE_H + cx.theme.spacing.sm + FORECAST_ROW_H
}

/// The weather block's two lines: what it says and, under it, the place.
/// With a reading the first line is the reading and leads with its icon;
/// without one it says what is missing, in the quiet ink.
fn weather(cx: &PageCx<'_>) -> View {
    let theme = cx.theme;
    let (icon, line, ink, weight, caption) = match cx.weather {
        None => (
            None,
            copy::WEATHER_NO_PLACE.to_owned(),
            Role::TextLo,
            Weight::Regular,
            copy::WEATHER_NO_PLACE_HINT.to_owned(),
        ),
        Some(WeatherReading {
            label,
            current: None,
        }) => (
            None,
            copy::WEATHER_NO_DATA.to_owned(),
            Role::TextLo,
            Weight::Regular,
            copy::weather_unread(label),
        ),
        Some(WeatherReading {
            label,
            current: Some(now),
        }) => (
            condition_icon(now.code, now.daylight),
            format!(
                "{} · {}",
                copy::celsius(now.celsius),
                copy::weather_condition(now.code)
            ),
            Role::TextHi,
            Weight::Semibold,
            place_line(cx, label, now),
        ),
    };
    let icon = icon.map(|name| {
        view::icon(Key::named("clock-weather-icon"), name, WEATHER_ICON).tint(Role::TextHi)
    });
    let texts = view::col(Key::named("clock-weather-text"))
        .clip()
        .grow()
        .child(
            centred(view::row(Key::named("clock-weather-line")))
                .gap(theme.spacing.xs)
                .children(icon)
                .child(view::text(
                    Key::named("clock-weather-now"),
                    &line,
                    text_style(theme.type_scale.body, weight, false, ink),
                )),
        )
        .child(view::text(
            Key::named("clock-weather-place"),
            &caption,
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ));
    // The button opens the picker; with a place it is the quiet one.
    let pick = if cx.weather.is_some() {
        ghost_button(cx, copy::WEATHER_CHANGE)
    } else {
        button(
            place::open_key(),
            copy::WEATHER_PICK,
            ButtonKind::Normal,
            true,
            cx.controls,
        )
    };
    centred(view::row(Key::named("clock-weather")))
        .height(WEATHER_H)
        .gap(theme.spacing.sm)
        .child(texts)
        .child(pick)
}

/// The weather block's button once a place is set: a hover and a focus ring,
/// no fill, in the quiet ink.
fn ghost_button(cx: &PageCx<'_>, label: &str) -> View {
    let theme = cx.theme;
    centred(view::row(place::open_key()))
        .height(control::CAPSULE_BUTTON_HEIGHT)
        .padding_xy(theme.spacing.md, 0.0)
        .radius(theme.radius_button)
        .interactive()
        .focusable()
        .child(view::text(
            Key::named("clock-weather-pick-label"),
            label,
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
        ))
}

/// The place and when its reading arrived; an empty label leaves the time.
fn place_line(cx: &PageCx<'_>, label: &str, now: &Conditions) -> String {
    let updated = copy::weather_updated(&wall_clock::format_local(now.taken_unix, cx.utc_offset));
    let label = place::cut(label, PLACE_LABEL_CHARS);
    if label.is_empty() {
        updated
    } else {
        format!("{label} · {updated}")
    }
}

/// The next days under a hairline, one equal cell each: the weekday, the
/// day's icon, its highest temperature and, quieter, its lowest.
fn forecast(cx: &PageCx<'_>, days: &[Day]) -> View {
    let theme = cx.theme;
    let width = cx.content_width() / days.len().max(1) as f32;
    let degrees = |key: Key, value: i16, ink: Role| {
        view::text(
            key,
            &copy::bar_weather(value),
            text_style(theme.type_scale.body, Weight::Regular, true, ink),
        )
    };
    let cells = days.iter().zip(0u64..).map(|(day, index)| {
        // A forecast's day is drawn by day: the sun, never the moon.
        let icon = condition_icon(day.code, true).map(|name| {
            view::icon(
                Key::indexed("clock-forecast-icon", index),
                name,
                WEATHER_ICON,
            )
            .tint(Role::TextHi)
        });
        centred(view::row(Key::indexed("clock-forecast-day", index)))
            .size(width, FORECAST_ROW_H)
            .gap(theme.spacing.xs)
            .child(view::text(
                Key::indexed("clock-forecast-weekday", index),
                copy::weekday_short(day.weekday),
                text_style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
            ))
            .children(icon)
            .child(degrees(
                Key::indexed("clock-forecast-high", index),
                day.high,
                Role::TextHi,
            ))
            .child(degrees(
                Key::indexed("clock-forecast-low", index),
                day.low,
                Role::TextLo,
            ))
    });
    view::col(Key::named("clock-forecast"))
        .height(forecast_height(cx))
        .gap(theme.spacing.sm)
        .child(
            view::row(Key::named("clock-forecast-rule"))
                .height(FORECAST_RULE_H)
                .fill(Role::Divider),
        )
        .child(view::row(Key::named("clock-forecast-days")).children(cells))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_app_kit::fit::{check_fit, FitFault};
    use celestina_paint::{TextStyle, Theme};
    use celestina_ui::{Tree, ViewKind};

    use super::*;
    use crate::island::pages::NameOwner;

    fn today(year: i32, month: u8, day: u8) -> Today {
        Today {
            year,
            month,
            day,
            weekday: celestina_shell::calendar::weekday(year, month, day),
        }
    }

    fn reading() -> WeatherReading {
        WeatherReading {
            label: "Madrid".to_owned(),
            current: Some(Conditions {
                celsius: 12,
                code: 3,
                daylight: true,
                forecast: None,
                // 2026-10-17 14:05 UTC.
                taken_unix: 1_792_245_900,
            }),
        }
    }

    /// [`reading`] with the three days after a Saturday.
    fn reading_with_forecast() -> WeatherReading {
        let day = |weekday, code, high, low| Day {
            weekday,
            code,
            high,
            low,
        };
        let mut place = reading();
        if let Some(now) = &mut place.current {
            now.forecast = Some([
                day(6, 3, 11, 3),
                day(0, celestina_shell::weather::UNKNOWN_CODE, 9, 2),
                day(1, 0, 10, -5),
            ]);
        }
        place
    }

    fn with<R>(
        today: Option<Today>,
        weather: Option<&WeatherReading>,
        offset: i32,
        f: impl FnOnce(&PageCx<'_>) -> R,
    ) -> R {
        let theme = Theme::dark();
        let owners = NameOwner::default();
        crate::island::pages::at_rest(&theme, |controls| {
            f(&PageCx {
                controls,
                content_w: None,
                theme: &theme,
                max_size: (760.0, 560.0),
                model: None,
                output: "DP-1",
                owners: &owners,
                do_not_disturb: false,
                history: &[],
                items: &[],
                tray_card: None,
                sysmon: None,
                weather,
                today,
                month_offset: offset,
                places: None,
                utc_offset: 0,
                clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
                connectivity: &crate::connectivity::state::ConnectivityState::default(),
                phone: &celestina_shell::phone::PhoneState::Absent,
                media: &crate::island::pages::media::NO_MEDIA,
                step: None,
                live: crate::island::pages::live::nothing(),
            })
        })
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    fn text_of(v: &View, key: Key) -> Option<String> {
        match &find(v, key)?.kind {
            ViewKind::Text { text, .. } => Some(text.clone()),
            _ => None,
        }
    }

    fn fake_measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (6.0 * s.chars().count() as f32, 14.0)
    }

    fn laid_out(v: View) -> Tree {
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(v, Instant::now());
        tree.layout_measured((600.0, 600.0), fake_measure);
        tree
    }

    fn day_keys(v: &View) -> usize {
        (1..=31u64)
            .filter(|d| find(v, Key::indexed("clock-day", *d)).is_some())
            .count()
    }

    #[test]
    fn the_buttons_become_steps_and_nothing_else_does() {
        assert_eq!(month_step(previous_key()), Some(Step::Previous));
        assert_eq!(month_step(today_key()), Some(Step::Today));
        assert_eq!(month_step(next_key()), Some(Step::Next));
        for other in [Key::named("clock"), Key::named("close"), Key::STALE] {
            assert_eq!(month_step(other), None);
        }
    }

    #[test]
    fn steps_move_the_offset_and_stop_at_the_bound() {
        assert_eq!(Step::Next.apply(0), 1);
        assert_eq!(Step::Previous.apply(0), -1);
        assert_eq!(Step::Today.apply(-37), 0);
        assert_eq!(Step::Next.apply(MAX_OFFSET), MAX_OFFSET);
        assert_eq!(Step::Previous.apply(-MAX_OFFSET), -MAX_OFFSET);
        assert_eq!(Step::Next.apply(i32::MAX), MAX_OFFSET);
        assert_eq!(Step::Previous.apply(i32::MIN), -MAX_OFFSET);
    }

    #[test]
    fn the_shown_month_crosses_years_both_ways() {
        let t = today(2026, 1, 15);
        let at = |o| shown_month(t, o).map(|m| (m.year, m.month));
        assert_eq!(at(0), Some((2026, 1)));
        assert_eq!(at(-1), Some((2025, 12)));
        assert_eq!(at(11), Some((2026, 12)));
        assert_eq!(at(12), Some((2027, 1)));
        assert_eq!(at(-13), Some((2024, 12)));
        assert_eq!(at(MAX_OFFSET), Some((2126, 1)));
        assert_eq!(at(-MAX_OFFSET), Some((1926, 1)));
    }

    #[test]
    fn february_of_a_leap_year_has_twenty_nine_days_starting_on_a_thursday() {
        let t = today(2024, 2, 10);
        with(Some(t), None, 0, |cx| {
            let v = Clock.view(cx);
            assert_eq!(
                text_of(&v, Key::named("clock-month")),
                Some("Febrero de 2024".to_owned())
            );
            assert_eq!(day_keys(&v), 29);
            assert!(find(&v, Key::indexed("clock-day", 30)).is_none());
            let tree = laid_out(v);
            let cell = cell_width(cx);
            let rect = |d| {
                let id = tree
                    .node_by_key(Key::indexed("clock-day", d))
                    .expect("a day");
                tree.rect(id)
            };
            let first = rect(1);
            let last = rect(29);
            let grid = tree.node_by_key(Key::named("clock-grid")).expect("grid");
            let origin = tree.rect(grid);
            // 1 February 2024 was a Thursday: the fourth column, first week.
            assert!((first.x - origin.x - 3.0 * cell).abs() < 1.0, "{first:?}");
            assert!((first.y - origin.y).abs() < 0.01);
            // 29 February is a Thursday too, four weeks later.
            assert!((last.x - origin.x - 3.0 * cell).abs() < 1.0);
            assert!((last.y - origin.y - 4.0 * CELL_H).abs() < 1.0);
        });
    }

    #[test]
    fn a_month_that_needs_six_weeks_fits_the_grid() {
        // September 2024 starts on a Sunday and has 30 days: six rows.
        let t = today(2024, 9, 30);
        with(Some(t), None, 0, |cx| {
            let v = Clock.view(cx);
            assert_eq!(day_keys(&v), 30);
            let tree = laid_out(v);
            let grid = tree.rect(tree.node_by_key(Key::named("clock-grid")).expect("grid"));
            let first = tree.rect(tree.node_by_key(Key::indexed("clock-day", 1)).expect("1"));
            let last = tree.rect(tree.node_by_key(Key::indexed("clock-day", 30)).expect("30"));
            assert!(
                (first.x - grid.x - 6.0 * cell_width(cx)).abs() < 1.0,
                "Sunday"
            );
            assert!((last.y - grid.y - 5.0 * CELL_H).abs() < 1.0, "sixth week");
            assert!((last.x - grid.x).abs() < 1.0, "Monday");
            assert!((grid.h - 6.0 * CELL_H).abs() < 0.01);
        });
    }

    #[test]
    fn the_grid_keeps_its_height_whatever_the_month() {
        let heights: Vec<f32> = [(2026, 2), (2024, 9), (2026, 10)]
            .into_iter()
            .map(|(y, m)| {
                with(Some(today(y, m, 1)), None, 0, |cx| {
                    let tree = laid_out(Clock.view(cx));
                    tree.rect(tree.node_by_key(Key::named("clock-grid")).expect("grid"))
                        .h
                })
            })
            .collect();
        assert!(
            heights.iter().all(|h| (*h - heights[0]).abs() < 0.01),
            "{heights:?}"
        );
    }

    #[test]
    fn today_is_highlighted_only_in_the_current_month() {
        let t = today(2024, 2, 29);
        let accent = |v: &View, day| {
            matches!(
                find(v, Key::indexed("clock-day", day)).map(|c| &c.kind),
                Some(ViewKind::Box {
                    fill: Some(Role::Accent),
                    ..
                })
            )
        };
        with(Some(t), None, 0, |cx| {
            let v = Clock.view(cx);
            assert!(accent(&v, 29));
            assert!((1..29).all(|d| !accent(&v, d)));
        });
        for offset in [-1, 1, 12] {
            with(Some(t), None, offset, |cx| {
                let v = Clock.view(cx);
                assert!((1..=28).all(|d| !accent(&v, d)), "offset {offset}");
            });
        }
        // Going back to the current month restores it.
        with(Some(t), None, Step::Today.apply(5), |cx| {
            assert!(accent(&Clock.view(cx), 29));
        });
    }

    #[test]
    fn the_header_has_the_seven_initials_monday_first() {
        with(Some(today(2026, 10, 17)), None, 0, |cx| {
            let v = Clock.view(cx);
            let initials: Vec<String> = (0..7u64)
                .filter_map(|i| text_of(&v, Key::indexed("clock-weekday-label", i)))
                .collect();
            assert_eq!(initials, ["L", "M", "X", "J", "V", "S", "D"]);
        });
    }

    #[test]
    fn the_three_buttons_are_icons_named_and_focusable() {
        with(Some(today(2026, 10, 17)), None, 0, |cx| {
            let v = Clock.view(cx);
            for (key, name, icon) in [
                (previous_key(), "Anterior", "chevron-left"),
                (today_key(), "Hoy", "calendar"),
                (next_key(), "Siguiente", "chevron-right"),
            ] {
                let button = find(&v, key).expect("a button");
                assert!(button.interactive && button.focusable);
                assert_eq!(
                    button
                        .label
                        .as_ref()
                        .map(celestina_ui::view::LabelText::as_str),
                    Some(name)
                );
                assert_eq!(button.children.len(), 1, "no text");
                assert!(matches!(
                    &button.children[0].kind,
                    ViewKind::Icon { key, .. }
                        if *key == celestina_paint::IconKey::Semantic(icon)
                ));
            }
            assert_eq!(Clock.title(), "Reloj");
        });
    }

    #[test]
    fn without_a_place_or_a_reading_the_weather_block_says_what_is_missing() {
        let t = today(2026, 10, 17);
        let lines = |weather: Option<&WeatherReading>| {
            with(Some(t), weather, 0, |cx| {
                let v = Clock.view(cx);
                assert!(find(&v, Key::named("clock-weather-icon")).is_none());
                assert!(find(&v, Key::named("clock-forecast")).is_none());
                (
                    text_of(&v, Key::named("clock-weather-now")).expect("a line"),
                    text_of(&v, Key::named("clock-weather-place")).expect("a caption"),
                )
            })
        };
        assert_eq!(
            lines(None),
            (
                copy::WEATHER_NO_PLACE.to_owned(),
                copy::WEATHER_NO_PLACE_HINT.to_owned()
            )
        );
        let unread = WeatherReading {
            current: None,
            ..reading()
        };
        assert_eq!(
            lines(Some(&unread)),
            (
                copy::WEATHER_NO_DATA.to_owned(),
                copy::weather_unread("Madrid")
            )
        );
        // Every state keeps the block where it is and as tall.
        let block = |weather: Option<&WeatherReading>| {
            with(Some(t), weather, 0, |cx| {
                let tree = laid_out(Clock.view(cx));
                tree.rect(
                    tree.node_by_key(Key::named("clock-weather"))
                        .expect("block"),
                )
            })
        };
        let r = reading();
        assert_eq!(block(None), block(Some(&unread)));
        assert_eq!(block(None), block(Some(&r)));
        assert_eq!(block(None).h, WEATHER_H);
    }

    #[test]
    fn the_forecast_shows_three_equal_days_under_the_reading() {
        let t = today(2026, 10, 17);
        let r = reading_with_forecast();
        with(Some(t), Some(&r), 0, |cx| {
            let v = Clock.view(cx);
            let cell = |name: &'static str, index: u64| text_of(&v, Key::indexed(name, index));
            let texts: Vec<_> = (0..3)
                .map(|i| {
                    (
                        cell("clock-forecast-weekday", i).expect("a weekday"),
                        cell("clock-forecast-high", i).expect("a high"),
                        cell("clock-forecast-low", i).expect("a low"),
                    )
                })
                .collect();
            let own = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
            assert_eq!(
                texts,
                vec![
                    own("dom", "11°", "3°"),
                    own("lun", "9°", "2°"),
                    own("mar", "10°", "-5°")
                ]
            );
            // An undetermined day has no icon; a clear one is the sun.
            assert!(find(&v, Key::indexed("clock-forecast-icon", 0)).is_some());
            assert!(find(&v, Key::indexed("clock-forecast-icon", 1)).is_none());
            assert!(matches!(
                find(&v, Key::indexed("clock-forecast-icon", 2)).map(|icon| &icon.kind),
                Some(ViewKind::Icon { key, .. })
                    if *key == celestina_paint::IconKey::Semantic("sun")
            ));

            let tree = laid_out(v);
            let rect = |key| tree.rect(tree.node_by_key(key).expect("laid out"));
            let block = rect(Key::named("clock-weather"));
            let days = rect(Key::named("clock-forecast"));
            assert_eq!(days.y, block.y + block.h + cx.theme.spacing.sm);
            assert_eq!(days.h, forecast_height(cx));
            let cells: Vec<_> = (0..3)
                .map(|i| rect(Key::indexed("clock-forecast-day", i)))
                .collect();
            // Equal thirds, to the pixel the layout rounds each one to.
            assert!(
                cells
                    .iter()
                    .all(|c| (c.w - cells[0].w).abs() <= 1.0 && c.y == cells[0].y),
                "{cells:?}"
            );
            assert!((cells[2].x + cells[2].w - (days.x + days.w)).abs() <= 1.0);
        });
        // The page asks for the forecast's room, and the content fits it.
        let plain = reading();
        let without = with(Some(t), Some(&plain), 0, |cx| Clock.wants(cx));
        with(Some(t), Some(&r), 0, |cx| {
            let wants = Clock.wants(cx);
            assert_eq!(
                wants.1 - without.1,
                cx.theme.spacing.sm + forecast_height(cx)
            );
            let tree = laid_out(Clock.view(cx));
            let root = tree.rect(tree.node_by_key(Key::named("clock")).expect("root"));
            assert!(root.h <= wants.1 - chrome_height(cx.theme) + 0.5);
        });
    }

    #[test]
    fn the_weather_reading_shows_below_the_grid_with_its_icon() {
        let t = today(2026, 10, 17);
        let r = reading();
        with(Some(t), Some(&r), 0, |cx| {
            let v = Clock.view(cx);
            assert!(find(&v, Key::named("clock-weather-icon")).is_some());
            assert_eq!(
                text_of(&v, Key::named("clock-weather-now")),
                Some("12 °C · Nublado".to_owned())
            );
            assert_eq!(
                text_of(&v, Key::named("clock-weather-place")),
                Some("Madrid · actualizado 14:05".to_owned())
            );
            let tree = laid_out(v);
            let grid = tree.rect(tree.node_by_key(Key::named("clock-grid")).expect("grid"));
            let block = tree.rect(
                tree.node_by_key(Key::named("clock-weather"))
                    .expect("block"),
            );
            assert!(block.y >= grid.y + grid.h);
        });
        // The local offset moves the time; an empty label leaves only it.
        let unnamed = WeatherReading {
            label: String::new(),
            ..reading()
        };
        let theme = Theme::dark();
        let owners = NameOwner::default();
        let v = crate::island::pages::at_rest(&theme, |controls| {
            Clock.view(&PageCx {
                controls,
                content_w: None,
                theme: &theme,
                max_size: (760.0, 560.0),
                model: None,
                output: "DP-1",
                owners: &owners,
                do_not_disturb: false,
                history: &[],
                items: &[],
                tray_card: None,
                sysmon: None,
                weather: Some(&unnamed),
                today: Some(t),
                month_offset: 0,
                places: None,
                utc_offset: 7_200,
                clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
                connectivity: &crate::connectivity::state::ConnectivityState::default(),
                phone: &celestina_shell::phone::PhoneState::Absent,
                media: &crate::island::pages::media::NO_MEDIA,
                step: None,
                live: crate::island::pages::live::nothing(),
            })
        });
        assert_eq!(
            text_of(&v, Key::named("clock-weather-place")),
            Some("actualizado 16:05".to_owned())
        );
    }

    /// [`with`] showing the place picker.
    fn with_picker<R>(
        weather: Option<&WeatherReading>,
        picker: &place::PlacePicker,
        f: impl FnOnce(&PageCx<'_>) -> R,
    ) -> R {
        let theme = Theme::dark();
        let owners = NameOwner::default();
        crate::island::pages::at_rest(&theme, |controls| {
            f(&PageCx {
                controls,
                content_w: Some(328.0),
                theme: &theme,
                max_size: (760.0, 560.0),
                model: None,
                output: "DP-1",
                owners: &owners,
                do_not_disturb: false,
                history: &[],
                items: &[],
                tray_card: None,
                sysmon: None,
                weather,
                today: Some(today(2026, 10, 17)),
                month_offset: 0,
                places: Some(picker),
                utc_offset: 0,
                clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
                connectivity: &crate::connectivity::state::ConnectivityState::default(),
                step: None,
                phone: &celestina_shell::phone::PhoneState::Absent,
                media: &crate::island::pages::media::NO_MEDIA,
                live: crate::island::pages::live::nothing(),
            })
        })
    }

    /// The tree of `v` in the sheet's content width.
    fn laid_out_in_sheet(v: View) -> Tree {
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(v, Instant::now());
        tree.layout_measured((328.0, 600.0), fake_measure);
        tree
    }

    #[test]
    fn the_weather_block_holds_the_button_that_opens_the_picker() {
        let t = today(2026, 10, 17);
        let r = reading();
        let unread = WeatherReading {
            current: None,
            ..reading()
        };
        for (weather, label) in [
            (None, "Elegir lugar"),
            (Some(&unread), "Cambiar"),
            (Some(&r), "Cambiar"),
        ] {
            with(Some(t), weather, 0, |cx| {
                let v = Clock.view(cx);
                // The quiet button keeps its own label node; the ordinary
                // button's label is the control's.
                let pick = find(&v, place::open_key()).expect("the button");
                assert_eq!(
                    text_of(pick, Key::named("clock-weather-pick-label"))
                        .or_else(|| text_of(pick, Key::named("label"))),
                    Some(label.to_owned())
                );
                let tree = laid_out_in_sheet(v);
                let rect = |key| tree.rect(tree.node_by_key(key).expect("laid out"));
                let block = rect(Key::named("clock-weather"));
                let button = rect(place::open_key());
                let words = rect(Key::named("clock-weather-text"));
                assert_eq!(block.h, WEATHER_H);
                assert!(button.x + button.w <= block.x + block.w + 0.5, "{button:?}");
                assert!(words.x + words.w <= button.x + 0.5, "{words:?} {button:?}");
                assert!(find(&Clock.view(cx), place::open_key())
                    .is_some_and(|b| b.interactive && b.focusable));
            });
        }
    }

    #[test]
    fn the_picker_shows_each_state_in_the_same_room_and_nothing_overflows() {
        use celestina_settings::shell_file::Location;
        use celestina_shell::places::Place;
        let place_found = Place {
            location: Location::new(40.4, -3.7, "Madrid").expect("a place"),
            detail: "Community of Madrid, Spain".to_owned(),
        };
        let found = place::Search::Found {
            typed: "Madrid".to_owned(),
            places: vec![place_found; 5],
        };
        let r = reading();
        let states = [
            (place::Search::Idle, "place-notice", copy::PLACE_NOTICE),
            (
                place::Search::Searching {
                    id: 1,
                    typed: "Madrid".to_owned(),
                },
                "place-searching",
                copy::PLACE_SEARCHING,
            ),
            (place::Search::Nothing, "place-nothing", copy::PLACE_NOTHING),
            (place::Search::Failed, "place-failed", copy::PLACE_FAILED),
            (found, "place-row", ""),
        ];
        for (weather, has_remove) in [(None, false), (Some(&r), true)] {
            for (search, tag, words) in &states {
                let picker = place::PlacePicker {
                    search: search.clone(),
                    selected: 1,
                };
                with_picker(weather, &picker, |cx| {
                    let v = Clock.view(cx);
                    assert!(find(&v, place::field_key()).is_some());
                    assert!(find(&v, place::back_key()).is_some());
                    assert_eq!(find(&v, place::remove_key()).is_some(), has_remove);
                    if words.is_empty() {
                        assert_eq!(
                            text_of(&v, Key::indexed("place-row-name", 4)),
                            Some("Madrid".to_owned())
                        );
                        assert!(find(&v, place::row_key(4)).is_some());
                        assert!(find(&v, place::row_key(5)).is_none());
                    } else {
                        assert_eq!(
                            text_of(&v, Key::named("place-message-text")).as_deref(),
                            Some(*words),
                            "{tag}"
                        );
                    }
                    let wants = Clock.wants(cx);
                    let tree = laid_out_in_sheet(v);
                    let rect = |key| tree.rect(tree.node_by_key(key).expect("laid out"));
                    let root = rect(Key::named("place-picker"));
                    let area = rect(Key::named("place-area"));
                    assert_eq!(area.h, 5.0 * cx.theme.row_height, "{tag}");
                    assert!(
                        root.h <= wants.1 - chrome_height(cx.theme) + 0.5,
                        "{tag} {root:?} {wants:?}"
                    );
                    // Every piece of text sits inside the content width.
                    for key in [
                        Key::named("place-title"),
                        Key::named("place-message-text"),
                        Key::indexed("place-row-name", 0),
                        Key::indexed("place-row-detail", 0),
                    ] {
                        if let Some(id) = tree.node_by_key(key) {
                            let text = tree.rect(id);
                            assert!(
                                text.x + text.w <= root.x + root.w + 0.5,
                                "{tag} {key:?} {text:?}"
                            );
                        }
                    }
                });
            }
        }
    }

    #[test]
    fn the_picker_asks_for_the_same_height_in_every_state() {
        let r = reading();
        let heights: Vec<f32> = [
            place::Search::Idle,
            place::Search::Nothing,
            place::Search::Failed,
        ]
        .into_iter()
        .map(|search| {
            let picker = place::PlacePicker {
                search,
                selected: 0,
            };
            with_picker(Some(&r), &picker, |cx| Clock.wants(cx).1)
        })
        .collect();
        assert!(
            heights.windows(2).all(|pair| pair[0] == pair[1]),
            "{heights:?}"
        );
    }

    #[test]
    fn the_page_asks_for_room_for_the_grid_and_the_weather() {
        let t = today(2026, 10, 17);
        let r = reading();
        let bare = with(Some(t), None, 0, |cx| Clock.wants(cx));
        let full = with(Some(t), Some(&r), 0, |cx| Clock.wants(cx));
        assert_eq!(bare.0, PAGE_SIZE.0);
        assert!(bare.1 >= PAGE_SIZE.1);
        // The block is there with or without a reading: the same room.
        assert_eq!(full.1, bare.1);
        // The grid fits the room it asked for.
        with(Some(t), Some(&r), 0, |cx| {
            let tree = laid_out(Clock.view(cx));
            let root = tree.rect(tree.node_by_key(Key::named("clock")).expect("root"));
            assert!(
                root.h <= full.1 - chrome_height(cx.theme) + 0.5,
                "{root:?} {full:?}"
            );
        });
    }

    #[test]
    fn the_page_fits() {
        let today = today(2026, 10, 17);
        let weather = reading_with_forecast();
        let build = |theme: &Theme, size: (f32, f32)| {
            with(Some(today), Some(&weather), 0, |cx| {
                let cx = PageCx { theme, ..*cx };
                view::col(Key::named("root"))
                    .size(size.0, size.1)
                    .padding(theme.spacing.xl)
                    .child(
                        view::col(Key::named("page"))
                            .width(cx.content_width())
                            .child(Clock.view(&cx)),
                    )
            })
        };
        let mut faults = check_fit(&build, (440.0, 560.0));
        // The page is the Island's: the room beside it is the wallpaper.
        faults.retain(|fault| !matches!(fault, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
        assert_eq!(faults, vec![]);
    }

    #[test]
    fn without_a_date_the_page_says_so_at_the_default_size() {
        with(None, None, 0, |cx| {
            let v = Clock.view(cx);
            assert_eq!(
                text_of(&v, Key::named("note-text")),
                Some(copy::CLOCK_NO_DATE.to_owned())
            );
            assert_eq!(Clock.wants(cx), PAGE_SIZE);
        });
        assert!(copy::CLOCK_NO_DATE.contains("fecha"));
    }

    #[test]
    fn the_no_date_line_fits_one_row() {
        with(None, None, 0, |cx| {
            let ViewKind::Text {
                text,
                style,
                max_width,
                ..
            } = find(&Clock.view(cx), Key::named("note-text"))
                .expect("a note")
                .kind
                .clone()
            else {
                panic!("a text");
            };
            let (_, h) = crate::island::pages::measure_real(&text, &style, max_width);
            let (_, one) = crate::island::pages::measure_real("A", &style, max_width);
            assert!(h <= one + 0.5, "wraps to {h} px");
        });
    }
}
