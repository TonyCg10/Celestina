//! The Weather piece: the temperature in whole degrees ("12°") with a
//! condition icon when the reading says what the sky does. It has no page of
//! its own: a click opens the Clock page, which shows the full reading.
//! Without a fresh reading the piece is absent.

use crate::bar::PART_GAP;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, Plate, View};

use celestina_shell::weather::UNKNOWN_CODE;

use super::{BarCx, Face, Gesture, PageEntry, PageId, Piece, PieceAction, PieceId, PieceInput};
use crate::{
    copy, glance,
    island::view::{centred, text_style},
    providers::weather::Conditions,
};

/// The condition icon's size, logical px.
const ICON: f32 = 16.0;
/// The space around the widget that still counts as the widget.
const HIT_PAD: f32 = 5.0;

/// The Weather piece.
#[derive(Clone, Copy, Debug)]
pub struct Weather;

fn widget_key() -> Key {
    Key::named("weather")
}

/// The semantic icon for Open-Meteo `code` by day or night, or `None` for a
/// reading that carried no code: an undetermined sky gets no picture.
#[must_use]
pub fn condition_icon(code: u8, daylight: bool) -> Option<&'static str> {
    match code {
        UNKNOWN_CODE => None,
        0 | 1 if daylight => Some("sun"),
        0 | 1 => Some("moon"),
        _ => Some("cloud"),
    }
}

/// The reading's text, as the bar shows it and the sheet's subtitle repeats
/// it.
fn text_of(now: Conditions) -> String {
    copy::bar_weather(now.celsius)
}

impl Piece for Weather {
    fn id(&self) -> PieceId {
        PieceId(glance::WEATHER_PIECE)
    }

    fn name(&self) -> &'static str {
        copy::PIECE_WEATHER
    }

    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        let now = cx.weather?.current?;
        let icon = condition_icon(now.code, now.daylight)
            .map(|name| view::icon(Key::named("weather-icon"), name, ICON).tint(Role::TextHi));
        Some(
            centred(view::row(widget_key()))
                .padding(HIT_PAD)
                .gap(PART_GAP)
                .radius(cx.theme.radius_md)
                .interactive()
                .plate(Plate::Piece)
                .focusable()
                .children(icon)
                .child(view::text(
                    Key::named("weather-text"),
                    &text_of(now),
                    text_style(
                        cx.theme.type_scale.body,
                        Weight::Regular,
                        true,
                        Role::TextHi,
                    ),
                )),
        )
    }

    /// The condition icon (the Clock page's own while the set has none) and
    /// the reading; a click opens the Clock page as a sheet.
    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        let now = cx.weather.and_then(|place| place.current);
        let face = Face::of_page(PageId::CLOCK, now.map(text_of))?;
        let icon = now
            .and_then(|now| condition_icon(now.code, now.daylight))
            .unwrap_or(face.icon);
        Some(Face { icon, ..face })
    }

    /// The Clock page shows the reading; the piece has no tab of its own.
    fn page(&self) -> Option<PageEntry> {
        None
    }

    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        match (input.key == widget_key(), input.gesture) {
            (true, Gesture::Primary) => PieceAction::OpenPage(PageId::CLOCK),
            _ => PieceAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::Theme;
    use celestina_ui::ViewKind;

    use super::*;
    use crate::{
        island::pages::NameOwner, pieces::tests_support::weather_reading as reading,
        providers::weather::WeatherReading,
    };

    fn with<R>(weather: Option<&WeatherReading>, f: impl FnOnce(&BarCx<'_>) -> R) -> R {
        let theme = Theme::dark();
        let owners = NameOwner::default();
        f(&BarCx {
            storage: &crate::pieces::NO_STORAGE,
            peripherals: &[],
            controls: None,
            theme: &theme,
            output: "DP-1",
            model: None,
            owners: &owners,
            do_not_disturb: false,
            history: &[],
            items: &[],
            tray_hidden: &[],
            tray_open: false,
            tray_peek: None,
            sysmon: None,
            weather,
            today: None,
            clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
            connectivity: &crate::connectivity::state::ConnectivityState::default(),
            levels: crate::pieces::Levels::default(),
            phone: &celestina_shell::phone::PhoneState::Absent,
            media: &crate::island::pages::media::NO_MEDIA,
            updates: &crate::pieces::NO_UPDATES,
            recording: None,
            asking: None,
            live: &[],
        })
    }

    #[test]
    fn without_a_fresh_reading_the_piece_is_absent() {
        assert!(with(None, |cx| Weather.bar(cx)).is_none());
        // A place the service has not answered for is no reading either.
        let unread = WeatherReading {
            current: None,
            ..reading(12, 3, true)
        };
        assert!(with(Some(&unread), |cx| Weather.bar(cx)).is_none());
        // Its face is the Clock page's own, with no reading to repeat.
        let bare = with(None, |cx| Weather.face(cx)).map(|face| face.icon);
        let face = with(Some(&unread), |cx| Weather.face(cx)).map(|face| face.icon);
        assert_eq!(face, bare);
    }

    #[test]
    fn the_widget_is_the_temperature_with_the_icon_when_there_is_one() {
        let r = reading(12, 3, true);
        let v = with(Some(&r), |cx| Weather.bar(cx)).expect("a widget");
        assert_eq!(v.key, widget_key());
        assert!(v.interactive && v.focusable);
        assert_eq!(v.children.len(), 2);
        assert!(matches!(v.children[0].kind, ViewKind::Icon { .. }));
        let ViewKind::Text { text, .. } = &v.children[1].kind else {
            panic!("a text");
        };
        assert_eq!(text, "12°");

        // An undetermined sky has no icon: text only, and a negative reading
        // shows its sign.
        let unknown = reading(-3, UNKNOWN_CODE, false);
        let v = with(Some(&unknown), |cx| Weather.bar(cx)).expect("a widget");
        assert_eq!(v.children.len(), 1);
        let ViewKind::Text { text, .. } = &v.children[0].kind else {
            panic!("a text");
        };
        assert_eq!(text, "-3°");
    }

    #[test]
    fn the_icon_follows_the_condition_and_the_daylight() {
        assert_eq!(condition_icon(0, true), Some("sun"));
        assert_eq!(condition_icon(1, true), Some("sun"));
        assert_eq!(condition_icon(0, false), Some("moon"));
        assert_eq!(condition_icon(1, false), Some("moon"));
        assert_eq!(condition_icon(UNKNOWN_CODE, true), None);
        assert_eq!(condition_icon(UNKNOWN_CODE, false), None);
        assert_eq!(condition_icon(3, false), Some("cloud"));
        assert_eq!(condition_icon(63, true), Some("cloud"));
        assert_eq!(condition_icon(95, false), Some("cloud"));
    }

    #[test]
    fn the_icons_it_names_exist_in_the_icon_set() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../celestina-style/icons");
        for code in [0, 1, 3, 63, 95] {
            for daylight in [true, false] {
                if let Some(name) = condition_icon(code, daylight) {
                    assert!(dir.join(format!("{name}.svg")).is_file(), "{name}");
                }
            }
        }
    }

    #[test]
    fn a_click_opens_the_clock_page_and_the_piece_has_no_page_of_its_own() {
        let r = reading(12, 0, true);
        with(Some(&r), |cx| {
            let act = |key, gesture| Weather.activate(&PieceInput { key, gesture, cx });
            assert_eq!(
                act(widget_key(), Gesture::Primary),
                PieceAction::OpenPage(PageId::CLOCK)
            );
            assert_eq!(act(widget_key(), Gesture::Context), PieceAction::None);
            assert_eq!(act(Key::named("x"), Gesture::Primary), PieceAction::None);
        });
        assert!(Weather.page().is_none());
        assert_eq!(Weather.id().as_str(), "weather");
        assert_eq!(Weather.name(), "Tiempo");
    }
}
