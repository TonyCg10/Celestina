//! The Clock page (CEL-2-K): the month calendar, Monday first, with buttons
//! to the previous month, back to today and to the next one; beside it the
//! hour and the weather, each a tile of its own, and under both the next days
//! when the reading carries them. The weather tile opens the place picker.
//!
//! The page only describes. Which month it shows is the Island's state (an
//! offset from the current month, reset when the page closes); a click or
//! Enter on a button is turned into a [`Step`] by [`month_step`].

use celestina_paint::{Role, Weight};
use celestina_shell::{calendar::Month, glance::Today, weather::Day};
use celestina_ui::{view, Key, Tile, View};
use taffy::{Dimension, JustifyContent};

use super::{note_list, place, PageCx, PageView, TILE_RADIUS};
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
/// The longest place label the weather tile's caption shows.
const PLACE_LABEL_CHARS: usize = 20;
/// A weather icon's size, the capsule's.
const WEATHER_ICON: f32 = crate::island::view::WEATHER_ICON;
/// The forecast's row of days.
const FORECAST_ROW_H: f32 = 20.0;
/// The padding inside the calendar tile and the forecast tile.
const TILE_PAD: f32 = 12.0;
/// The forecast tile: the row of days and its padding.
const FORECAST_TILE_H: f32 = FORECAST_ROW_H + 2.0 * TILE_PAD;
/// The calendar tile's width.
const CALENDAR_W: f32 = 316.0;
/// The room the calendar tile leaves under its grid and between its parts.
const CALENDAR_SLACK: f32 = 16.0;
/// The calendar tile's height, and so the height of the tiles beside it.
const CALENDAR_H: f32 =
    2.0 * TILE_PAD + BUTTON_ROW + HEADER_H + CELL_H * WEEKS as f32 + CALENDAR_SLACK;
/// The type size of a fact's figure.
const FACT_BIG_PX: f32 = 30.0;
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

/// The Clock page's width as a capsule sheet, logical px: the Island page's.
const SHEET_W: f32 = PAGE_SIZE.0;

/// The width of one day cell: the calendar tile's inside, in seven.
fn cell_width() -> f32 {
    (CALENDAR_W - 2.0 * TILE_PAD) / 7.0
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
        let Some((today, month)) = cx
            .today
            .and_then(|today| Some((today, shown_month(today, cx.month_offset)?)))
        else {
            return view::col(Key::named("clock")).child(note_list(
                cx.theme,
                Key::named("clock-note"),
                copy::CLOCK_NO_DATE,
            ));
        };
        let gap = cx.theme.spacing.sm;
        let top = view::row(Key::named("clock-top"))
            .gap(gap)
            .child(calendar(cx, &month))
            .child(
                view::col(Key::named("clock-facts"))
                    .grow()
                    .gap(gap)
                    .child(hour(cx, today))
                    .child(weather(cx)),
            );
        let days = forecast_of(cx).map(|days| forecast(cx, &days));
        view::col(Key::named("clock"))
            .gap(gap)
            .child(top)
            .children(days)
    }

    fn sheet_width(&self) -> Option<f32> {
        Some(SHEET_W)
    }

    /// The default size, taller when the tiles need it.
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
        let days = forecast_of(cx).map_or(0.0, |_| cx.theme.spacing.sm + FORECAST_TILE_H);
        (
            PAGE_SIZE.0,
            PAGE_SIZE.1.max(chrome_height(cx.theme) + CALENDAR_H + days),
        )
    }
}

/// The calendar tile: the month, its buttons, the weekdays and the weeks.
fn calendar(cx: &PageCx<'_>, month: &Month) -> View {
    view::col(Key::named("clock-calendar"))
        .size(CALENDAR_W, CALENDAR_H)
        .padding(TILE_PAD)
        .gap(cx.theme.spacing.xs)
        .radius(TILE_RADIUS)
        .tile(Tile::Plain {
            radius: TILE_RADIUS,
        })
        .child(nav(cx, month))
        .child(weekday_header(cx))
        .child(grid(cx, month, today_in(cx, month)))
}

/// A tile beside the calendar, its lines centred; both share the height.
fn fact(cx: &PageCx<'_>, key: Key) -> View {
    let mut tile = view::col(key)
        .grow()
        .padding_xy(cx.theme.spacing.lg, cx.theme.spacing.sm)
        .radius(TILE_RADIUS)
        .tile(Tile::Plain {
            radius: TILE_RADIUS,
        });
    tile.style.justify_content = JustifyContent::CENTER;
    tile.style.flex_basis = Dimension::length(0.0);
    tile
}

/// A fact's figure.
fn figure(text: &str) -> View {
    view::text(
        Key::named("fact-big"),
        text,
        text_style(FACT_BIG_PX, Weight::Semibold, true, Role::TextHi),
    )
}

/// A line under a fact's figure, wrapped to the tile.
fn fact_line(cx: &PageCx<'_>, key: &'static str, text: &str, size: f32, ink: Role) -> View {
    let width = cx.content_width() - CALENDAR_W - cx.theme.spacing.sm - 2.0 * cx.theme.spacing.lg;
    view::text(
        Key::named(key),
        text,
        text_style(size, Weight::Regular, false, ink),
    )
    .max_width(width)
}

/// The hour, as the capsule reads it, over today's date.
fn hour(cx: &PageCx<'_>, today: Today) -> View {
    let date = format!(
        "{} · {}",
        today.day,
        copy::month_title(today.year, today.month)
    );
    fact(cx, Key::named("clock-fact-hour"))
        .child(figure(cx.clock))
        .child(fact_line(
            cx,
            "fact-small",
            &date,
            cx.theme.type_scale.body,
            Role::TextHi,
        ))
}

/// The weather's tile: the reading with its condition's icon, or what is
/// missing; under it the place. The whole tile opens the place picker.
fn weather(cx: &PageCx<'_>) -> View {
    let (icon, big, small, caption) = match cx.weather {
        None => (
            None,
            copy::WEATHER_TITLE.to_owned(),
            copy::WEATHER_PICK,
            None,
        ),
        Some(WeatherReading {
            label,
            current: None,
        }) => (
            None,
            copy::WEATHER_TITLE.to_owned(),
            copy::WEATHER_NO_DATA,
            Some(copy::weather_unread(label)),
        ),
        Some(WeatherReading {
            label,
            current: Some(now),
        }) => (
            condition_icon(now.code, now.daylight),
            copy::celsius(now.celsius),
            copy::weather_condition(now.code),
            Some(place_line(cx, label, now)),
        ),
    };
    let name = if cx.weather.is_some() {
        copy::WEATHER_CHANGE_PLACE
    } else {
        copy::WEATHER_PICK
    };
    let icon = icon.map(|name| {
        view::icon(Key::named("clock-weather-icon"), name, WEATHER_ICON).tint(Role::TextHi)
    });
    let head = centred(view::row(Key::named("clock-weather-head")))
        .gap(cx.theme.spacing.sm)
        .child(figure(&big))
        .children(icon);
    let caption = caption.map(|text| {
        fact_line(
            cx,
            "clock-weather-place",
            &text,
            cx.theme.type_scale.caption,
            Role::TextLo,
        )
    });
    let mut tile = fact(cx, place::open_key())
        .label(name)
        .interactive()
        .focusable()
        .child(head)
        .child(fact_line(
            cx,
            "clock-weather-now",
            small,
            cx.theme.type_scale.body,
            Role::TextHi,
        ))
        .children(caption);
    tile.key = place::open_key();
    tile
}

/// The navigation row's height, a little taller than its round buttons.
const BUTTON_ROW: f32 = 40.0;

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
fn cell(key: Key, height: f32) -> View {
    let mut cell = centred(view::row(key)).size(cell_width(), height);
    cell.style.justify_content = JustifyContent::CENTER;
    cell
}

fn weekday_header(cx: &PageCx<'_>) -> View {
    view::row(Key::named("clock-weekdays")).children((0..7u8).map(|weekday| {
        cell(Key::indexed("clock-weekday", u64::from(weekday)), HEADER_H).child(view::text(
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
                return cell(Key::indexed("clock-blank", slot as u64), CELL_H);
            };
            let is_today = highlight == Some(day);
            let (role, weight) = if is_today {
                (Role::AccentInk, Weight::Semibold)
            } else {
                (Role::TextHi, Weight::Regular)
            };
            let mut day_cell = cell(Key::indexed("clock-day", u64::from(day)), CELL_H);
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

/// The next days in their own tile, one equal cell each: the weekday, the
/// day's icon, its highest temperature and, quieter, its lowest.
fn forecast(cx: &PageCx<'_>, days: &[Day]) -> View {
    let theme = cx.theme;
    let width = (cx.content_width() - 2.0 * TILE_PAD) / days.len().max(1) as f32;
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
    view::row(Key::named("clock-forecast"))
        .height(FORECAST_TILE_H)
        .padding(TILE_PAD)
        .radius(TILE_RADIUS)
        .tile(Tile::Plain {
            radius: TILE_RADIUS,
        })
        .children(cells)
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
                clock: "",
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
            let cell = cell_width();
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
                (first.x - grid.x - 6.0 * cell_width()).abs() < 1.0,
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
                // The icon, and the name the bubble shows under the pointer.
                assert_eq!(button.children.len(), 2);
                assert_eq!(
                    button.children[1].key,
                    Key::named(celestina_ui::BUBBLE_WRAP)
                );
                assert!(matches!(
                    &button.children[0].kind,
                    ViewKind::Icon { key, .. }
                        if *key == celestina_paint::IconKey::Semantic(icon)
                ));
            }
            assert_eq!(Clock.title(), "Reloj");
        });
    }

    /// The words of the weather tile: figure, line and caption.
    fn tile_words(weather: Option<&WeatherReading>) -> (String, String, Option<String>) {
        with(Some(today(2026, 10, 17)), weather, 0, |cx| {
            let v = Clock.view(cx);
            let tile = find(&v, place::open_key()).expect("the weather tile");
            (
                text_of(tile, Key::named("fact-big")).expect("a figure"),
                text_of(tile, Key::named("clock-weather-now")).expect("a line"),
                text_of(tile, Key::named("clock-weather-place")),
            )
        })
    }

    #[test]
    fn the_weather_tile_says_each_state() {
        let owned =
            |a: &str, b: &str, c: Option<&str>| (a.to_owned(), b.to_owned(), c.map(str::to_owned));
        assert_eq!(tile_words(None), owned("Tiempo", "Elegir lugar", None));
        let unread = WeatherReading {
            current: None,
            ..reading()
        };
        assert_eq!(
            tile_words(Some(&unread)),
            owned(
                "Tiempo",
                copy::WEATHER_NO_DATA,
                Some("Madrid · sin lectura reciente")
            )
        );
        assert_eq!(
            tile_words(Some(&reading())),
            owned("12 °C", "Nublado", Some("Madrid · actualizado 14:05"))
        );
    }

    #[test]
    fn only_a_reading_has_the_condition_icon_and_no_forecast_no_tile() {
        let unread = WeatherReading {
            current: None,
            ..reading()
        };
        for (weather, icon) in [
            (None, false),
            (Some(&unread), false),
            (Some(&reading()), true),
        ] {
            with(Some(today(2026, 10, 17)), weather, 0, |cx| {
                let v = Clock.view(cx);
                assert_eq!(find(&v, Key::named("clock-weather-icon")).is_some(), icon);
                assert!(find(&v, Key::named("clock-forecast")).is_none());
            });
        }
    }

    #[test]
    fn the_whole_weather_tile_is_one_named_press() {
        let unread = WeatherReading {
            current: None,
            ..reading()
        };
        for (weather, name) in [
            (None, copy::WEATHER_PICK),
            (Some(&unread), copy::WEATHER_CHANGE_PLACE),
            (Some(&reading()), copy::WEATHER_CHANGE_PLACE),
        ] {
            with(Some(today(2026, 10, 17)), weather, 0, |cx| {
                let v = Clock.view(cx);
                let tile = find(&v, place::open_key()).expect("the tile");
                assert!(tile.interactive && tile.focusable);
                assert_eq!(
                    tile.label
                        .as_ref()
                        .map(celestina_ui::view::LabelText::as_str),
                    Some(name)
                );
                assert!(tile.children.iter().all(|c| !c.interactive));
            });
        }
    }

    #[test]
    fn calendar_hour_and_weather_are_separate_tiles() {
        let r = reading_with_forecast();
        with(Some(today(2026, 10, 17)), Some(&r), 0, |cx| {
            let v = Clock.view(cx);
            let keys = [
                Key::named("clock-calendar"),
                Key::named("clock-fact-hour"),
                place::open_key(),
                Key::named("clock-forecast"),
            ];
            for key in keys {
                let tile = find(&v, key).expect("a tile").tile;
                assert!(matches!(tile, Some(Tile::Plain { .. })), "{key:?}");
            }
            let tree = laid_out_wide(v);
            let rect = |key| tree.rect(tree.node_by_key(key).expect("laid out"));
            let [calendar, hour, weather, days] = keys.map(rect);
            assert_eq!((calendar.w, calendar.h), (CALENDAR_W, CALENDAR_H));
            assert!(hour.x >= calendar.x + calendar.w, "{hour:?}");
            assert!((hour.h - weather.h).abs() <= 1.0, "{hour:?} {weather:?}");
            assert!(weather.y >= hour.y + hour.h);
            assert_eq!(days.y, calendar.y + calendar.h + cx.theme.spacing.sm);
            assert_eq!(days.w, cx.content_width());
        });
    }

    #[test]
    fn the_hour_tile_reads_the_islands_clock_and_todays_date() {
        with(Some(today(2026, 10, 17)), None, 2, |cx| {
            let v = Clock.view(&PageCx {
                clock: "14:05",
                ..*cx
            });
            let tile = find(&v, Key::named("clock-fact-hour")).expect("the hour");
            assert_eq!(
                text_of(tile, Key::named("fact-big")).as_deref(),
                Some("14:05")
            );
            assert_eq!(
                text_of(tile, Key::named("fact-small")).as_deref(),
                Some("17 · Octubre de 2026")
            );
        });
    }

    /// Every line of the weather tile stays inside it, measured with the
    /// real font, for every code and a long place.
    #[test]
    fn the_longest_weather_fits_its_tile() {
        for code in [0, 1, 2, 3, 45, 51, 61, 71, 80, 85, 95, 200] {
            let mut place = reading();
            place.label = "Santiago de Compostela".to_owned();
            if let Some(now) = &mut place.current {
                now.code = code;
                now.celsius = -18;
            }
            with(Some(today(2026, 10, 17)), Some(&place), 0, |cx| {
                let mut tree = Tree::new(false, &Theme::dark());
                tree.apply(Clock.view(cx), Instant::now());
                tree.layout_measured((cx.content_width(), 600.0), |text, style, width| {
                    crate::island::pages::measure_real(text, style, width)
                });
                let rect = |key| tree.rect(tree.node_by_key(key).expect("laid out"));
                let tile = rect(place::open_key());
                for key in [
                    "clock-weather-head",
                    "clock-weather-now",
                    "clock-weather-place",
                ] {
                    let line = rect(Key::named(key));
                    assert!(
                        line.y >= tile.y - 0.5 && line.y + line.h <= tile.y + tile.h + 0.5,
                        "{code} {key} {line:?} {tile:?}"
                    );
                }
            });
        }
    }

    #[test]
    fn the_forecast_shows_three_equal_days_in_their_own_tile() {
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

            let tree = laid_out_wide(v);
            let rect = |key| tree.rect(tree.node_by_key(key).expect("laid out"));
            let days = rect(Key::named("clock-forecast"));
            assert_eq!(days.h, FORECAST_TILE_H);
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
            let inner = days.x + days.w - TILE_PAD;
            assert!((cells[2].x + cells[2].w - inner).abs() <= 1.0);
        });
    }

    #[test]
    fn the_readings_time_follows_the_offset_and_an_empty_label_leaves_it() {
        let unnamed = WeatherReading {
            label: String::new(),
            ..reading()
        };
        with(Some(today(2026, 10, 17)), Some(&unnamed), 0, |cx| {
            let v = Clock.view(&PageCx {
                utc_offset: 7_200,
                ..*cx
            });
            assert_eq!(
                text_of(&v, Key::named("clock-weather-place")),
                Some("actualizado 16:05".to_owned())
            );
        });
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
                clock: "",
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

    /// The tree of `v` in the Clock page's content width.
    fn laid_out_wide(v: View) -> Tree {
        let width = PAGE_SIZE.0 - 2.0 * Theme::dark().spacing.lg;
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(v, Instant::now());
        // The real font, which wraps at a line's own width.
        tree.layout_measured((width, 600.0), |text, style, width| {
            crate::island::pages::measure_real(text, style, width)
        });
        tree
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
    fn the_page_is_taller_only_with_a_forecast() {
        let t = today(2026, 10, 17);
        let wants = |weather: Option<&WeatherReading>| {
            with(Some(t), weather, 0, |cx| {
                let wants = Clock.wants(cx);
                let tree = laid_out_wide(Clock.view(cx));
                let root = tree.rect(tree.node_by_key(Key::named("clock")).expect("root"));
                assert_eq!(root.h, wants.1 - chrome_height(cx.theme), "{wants:?}");
                wants
            })
        };
        let bare = wants(None);
        assert_eq!(bare.0, PAGE_SIZE.0);
        assert_eq!(wants(Some(&reading())), bare);
        assert_eq!(
            wants(Some(&reading_with_forecast())).1 - bare.1,
            Theme::dark().spacing.sm + FORECAST_TILE_H
        );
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
        let mut faults = check_fit(&build, (PAGE_SIZE.0 + 40.0, 560.0));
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
