//! The Media piece (the Now Bar design, "Bar capsule"): the contents of the
//! media capsule, drawn only while a player is shown. Waves run behind an
//! open area (the round cover and the title) and a play-pause button. A
//! click on the open area opens the Media page; a click on the button, or a
//! middle click on either, plays or pauses the shown player.

use crate::bar::PART_GAP;
use celestina_paint::{PixmapId, Role, Weight};
use celestina_shell::media::now_playing_line;
use celestina_ui::{view, Key, Plate, View, WaveShape};
use taffy::{JustifyContent, LengthPercentage};

use super::{BarCx, Face, Gesture, PageEntry, PageId, Piece, PieceAction, PieceId, PieceInput};
use crate::{
    bar::view::NOW_BAR_W,
    copy,
    island::{
        pages::media::{ellipsise, flat_line, Media as Page, MediaState, MARQUEE_GRAPHEMES},
        state::CAPSULE_H,
        view::{centred, text_style},
    },
    media::{cover::COVER_SIZE, MediaCommand},
    notifications::banners::line,
};

// The capsule's parts, logical px from its top left corner.

/// The waves' height above the bottom edge.
const WAVE_AMPLITUDE: f32 = 11.0;
/// The space before the open area, and between it and the button. Both sit
/// centred in the capsule's height.
const LEAD: f32 = 2.0;
const PARTS_GAP: f32 = 6.0;
/// The open area's size; its ends are round.
const OPEN_W: f32 = 234.0;
const OPEN_H: f32 = 32.0;
/// The space between the cover and the title.
const OPEN_GAP: f32 = 10.0;
/// The side of the round cover.
const ART: f32 = 28.0;
/// The note on the disc that stands for a missing cover.
const ART_ICON: f32 = 16.0;
/// The title's fixed width.
const TITLE_W: f32 = 190.0;
/// The play-pause button's side; it is round.
const BUTTON: f32 = 32.0;
/// The button's glyph.
const BUTTON_GLYPH: f32 = 16.0;

/// The longest line of the sheet's subtitle, which does not cut its text.
const FACE_GRAPHEMES: usize = 32;

/// The Media piece.
#[derive(Clone, Copy, Debug)]
pub struct Media;

/// The open area.
pub(crate) fn key() -> Key {
    Key::named("media")
}

/// The play-pause button.
#[must_use]
pub fn pause_key() -> Key {
    Key::named("media-pause-button")
}

/// Everything the bar draws of the media state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarSignature {
    /// Whether the shown player plays.
    pub playing: bool,
    /// What plays, else who plays it, on one line.
    pub line: String,
    /// The shown player's uploaded cover, if it has one.
    pub cover: Option<PixmapId>,
}

/// What the bar draws of `state`, and nothing it does not; `None` when the
/// piece is absent. Two states with the same signature draw the same bar, so
/// a change of position never redraws it.
#[must_use]
pub fn bar_signature(state: &MediaState) -> Option<BarSignature> {
    let shown = state.shown()?;
    let line = now_playing_line(&shown.artist, &shown.title);
    let line = if line.is_empty() {
        &shown.identity
    } else {
        &line
    };
    Some(BarSignature {
        playing: shown.playing,
        line: flat_line(line, MARQUEE_GRAPHEMES),
        cover: state.cover,
    })
}

/// The round cover, or the disc with a note that stands for it. The two take
/// each other's place at once.
fn art(cover: Option<PixmapId>) -> View {
    match cover {
        Some(id) => view::picture(
            Key::named("media-art"),
            id,
            (COVER_SIZE, COVER_SIZE),
            ART / 2.0,
        )
        .size(ART, ART)
        .at_once(),
        None => {
            let mut disc = centred(view::row(Key::named("media-disc")))
                .size(ART, ART)
                .radius(ART / 2.0)
                .fill(Role::ControlFill)
                .at_once();
            disc.style.justify_content = JustifyContent::CENTER;
            disc.child(
                view::icon(Key::named("media-disc-icon"), "music", ART_ICON).tint(Role::TextLo),
            )
        }
    }
}

/// The button's glyph for a player that plays or not.
pub(crate) fn button_glyph(playing: bool) -> &'static str {
    if playing {
        "media-pause-fill"
    } else {
        "media-play-fill"
    }
}

impl Media {
    /// The accessible name of the node `node` of the widget built from `cx`:
    /// the open area says what plays, the button what it does.
    #[must_use]
    pub fn label(node: Key, cx: &BarCx<'_>) -> Option<String> {
        let now = bar_signature(cx.media)?;
        if node == key() {
            Some(copy::bar_media_name(&now.line, now.playing))
        } else if node == pause_key() {
            let name = if now.playing {
                copy::MEDIA_PAUSE
            } else {
                copy::MEDIA_PLAY
            };
            Some(name.to_owned())
        } else {
            None
        }
    }
}

impl Piece for Media {
    fn id(&self) -> PieceId {
        PieceId("media")
    }

    fn name(&self) -> &'static str {
        copy::PAGE_MEDIA
    }

    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        let now = bar_signature(cx.media)?;
        let theme = cx.theme;
        let size = theme.type_scale.body;

        let waves = view::waves(
            Key::named("media-waves"),
            now.playing,
            WaveShape::Band {
                amplitude: WAVE_AMPLITUDE,
            },
        )
        .size(NOW_BAR_W, CAPSULE_H)
        .absolute(0.0, 0.0);

        let title = view::marquee(
            Key::named("media-line"),
            &now.line,
            text_style(size, Weight::Regular, false, Role::TextHi),
            now.playing,
        )
        .size(TITLE_W, line(size));
        let mut open = centred(view::row(key()))
            .size(OPEN_W, OPEN_H)
            .gap(OPEN_GAP)
            .radius(OPEN_H / 2.0)
            .interactive()
            .plate(Plate::Piece)
            .focusable()
            .child(art(now.cover))
            .child(title);
        open.style.padding.left = LengthPercentage::length(PART_GAP);

        let mut button = centred(view::row(pause_key()))
            .size(BUTTON, BUTTON)
            .radius(BUTTON / 2.0)
            .interactive()
            .plate(Plate::Piece)
            .focusable()
            .child(
                view::icon(
                    Key::named("media-button-glyph"),
                    button_glyph(now.playing),
                    BUTTON_GLYPH,
                )
                .tint(Role::TextHi),
            );
        button.style.justify_content = JustifyContent::CENTER;

        let mut now_bar = centred(view::row(Key::named("media-now")))
            .size(NOW_BAR_W, CAPSULE_H)
            .gap(PARTS_GAP)
            .children([waves, open, button]);
        now_bar.style.padding.left = LengthPercentage::length(LEAD);
        Some(now_bar)
    }

    /// The play-pause glyph and the bar's line, cut to the subtitle's room.
    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        match bar_signature(cx.media) {
            Some(now) => Some(Face {
                icon: if now.playing {
                    "media-pause"
                } else {
                    "media-play"
                },
                text: Some(ellipsise(&now.line, FACE_GRAPHEMES)),
            }),
            None => Face::of_page(PageId::MEDIA, None),
        }
    }

    fn page(&self) -> Option<PageEntry> {
        Some(PageEntry {
            id: PageId::MEDIA,
            view: &Page,
        })
    }

    /// The open area opens the page and the button plays or pauses, as a
    /// middle click on either does; the rest do nothing.
    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        let open = input.key == key();
        if !(open || input.key == pause_key()) || input.cx.media.shown().is_none() {
            return PieceAction::None;
        }
        match input.gesture {
            Gesture::Primary if open => PieceAction::OpenPage(PageId::MEDIA),
            Gesture::Primary | Gesture::Middle => PieceAction::Media(MediaCommand::PlayPause),
            Gesture::Context | Gesture::Scroll(..) => PieceAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::{IconKey, PixmapId, Rect, TextStyle, Theme};
    use celestina_ui::{Tree, ViewKind, WaveShape};
    use unicode_segmentation::UnicodeSegmentation;

    use super::*;
    use crate::{
        island::pages::NameOwner,
        pieces::{
            tests_support::{media_player as player, media_state as state},
            Axis,
        },
    };

    fn with<R>(media: &MediaState, f: impl FnOnce(&BarCx<'_>) -> R) -> R {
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
            media,
            sysmon: None,
            weather: None,
            today: None,
            clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
            connectivity: &crate::connectivity::state::ConnectivityState::default(),
            levels: crate::pieces::Levels::default(),
            phone: &celestina_shell::phone::PhoneState::Absent,
            updates: &crate::pieces::NO_UPDATES,
            recording: None,
            asking: None,
            live: &[],
        })
    }

    fn fake_measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (7.0 * s.chars().count() as f32, 16.0)
    }

    fn view_of(media: &MediaState) -> View {
        with(media, |cx| Media.bar(cx)).expect("widget")
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    fn node(v: &View, name: &str) -> View {
        find(v, Key::named(name)).expect(name).clone()
    }

    fn glyph(v: &View) -> IconKey {
        match node(v, "media-button-glyph").kind {
            ViewKind::Icon { key, .. } => key,
            other => panic!("a glyph, not {other:?}"),
        }
    }

    #[test]
    fn nothing_is_drawn_without_a_shown_player() {
        let hidden = |s: &MediaState| {
            assert!(with(s, |cx| Media.bar(cx)).is_none());
            assert_eq!(bar_signature(s), None);
        };
        hidden(&MediaState::default());
        let on = state(vec![player(true, "A", "T")]);
        let mut off = on.clone();
        off.duty_on = false;
        hidden(&off);
        let mut none = on.clone();
        none.active = None;
        hidden(&none);
        let mut away = on;
        away.unavailable = true;
        hidden(&away);
    }

    #[test]
    fn every_part_sits_where_the_capsule_design_puts_it() {
        let s = state(vec![player(true, "Artist", "Title")]);
        let theme = Theme::dark();
        let mut tree = Tree::new(true, &theme);
        tree.apply(view_of(&s), std::time::Instant::now());
        tree.layout_measured((282.0, 40.0), fake_measure);
        let at = |name: &str| {
            let r = tree.rect(tree.node_by_key(Key::named(name)).expect(name));
            (r.x, r.y, r.w, r.h)
        };
        assert_eq!(at("media-now"), (0.0, 0.0, 282.0, 40.0));
        assert_eq!(at("media-waves"), (0.0, 0.0, 282.0, 40.0));
        assert_eq!(at("media"), (2.0, 4.0, 234.0, 32.0));
        assert_eq!(at("media-disc"), (6.0, 6.0, 28.0, 28.0));
        assert_eq!(at("media-disc-icon"), (12.0, 12.0, 16.0, 16.0));
        let title: Rect = tree.rect(tree.node_by_key(Key::named("media-line")).expect("line"));
        assert_eq!((title.x, title.w), (44.0, 190.0));
        assert_eq!(title.h, line(theme.type_scale.body));
        assert!(
            (title.y + title.h / 2.0 - 20.0).abs() <= 0.5,
            "centred: {title:?}"
        );
        assert_eq!(at("media-pause-button"), (242.0, 4.0, 32.0, 32.0));
        assert_eq!(at("media-button-glyph"), (250.0, 12.0, 16.0, 16.0));
    }

    #[test]
    fn the_capsule_paints_waves_then_the_open_area_then_the_button() {
        let theme = Theme::dark();
        let s = state(vec![player(true, "Artist", "Title")]);
        let v = view_of(&s);
        assert_eq!(v.key, Key::named("media-now"));
        assert!(!v.interactive && !v.focusable);
        let keys: Vec<Key> = v.children.iter().map(|c| c.key).collect();
        assert_eq!(
            keys,
            [Key::named("media-waves"), key(), pause_key()],
            "paint order"
        );
        let waves = &v.children[0];
        assert!(!waves.interactive && !waves.focusable);
        assert_eq!(
            waves.kind,
            ViewKind::Waves {
                playing: true,
                shape: WaveShape::Band { amplitude: 11.0 }
            }
        );
        for part in &v.children[1..] {
            assert!(part.interactive && part.focusable, "{:?}", part.key);
            assert!(
                matches!(part.kind, ViewKind::Box { radius, fill: None, .. } if radius == 16.0),
                "{:?}",
                part.kind
            );
        }
        let ViewKind::Marquee {
            text,
            style,
            playing,
        } = node(&v, "media-line").kind
        else {
            panic!("the title is a marquee");
        };
        assert_eq!(text, "Artist - Title");
        assert!(playing);
        assert_eq!(style.size, theme.type_scale.body);
        assert_eq!(style.role, Role::TextHi);
        assert_eq!(glyph(&v), IconKey::Semantic("media-pause-fill"));
        // Paused: the other glyph, the same line, nothing moving.
        let v = view_of(&state(vec![player(false, "Artist", "Title")]));
        assert_eq!(glyph(&v), IconKey::Semantic("media-play-fill"));
        assert!(matches!(
            node(&v, "media-waves").kind,
            ViewKind::Waves { playing: false, .. }
        ));
        assert!(matches!(
            node(&v, "media-line").kind,
            ViewKind::Marquee { playing: false, ref text, .. } if text == "Artist - Title"
        ));
    }

    #[test]
    fn the_cover_is_a_round_picture_and_without_one_a_disc_with_a_note() {
        let mut s = state(vec![player(true, "A", "T")]);
        let v = view_of(&s);
        assert!(find(&v, Key::named("media-art")).is_none());
        let disc = node(&v, "media-disc");
        assert!(matches!(
            disc.kind,
            ViewKind::Box { fill: Some(Role::ControlFill), radius, .. } if radius == 14.0
        ));
        assert!(matches!(
            node(&v, "media-disc-icon").kind,
            ViewKind::Icon { key: IconKey::Semantic("music"), tint: Some(Role::TextLo), size }
                if size == 16.0
        ));
        s.cover = Some(PixmapId(7));
        let v = view_of(&s);
        assert!(find(&v, Key::named("media-disc")).is_none());
        assert_eq!(
            node(&v, "media-art").kind,
            ViewKind::Picture {
                id: PixmapId(7),
                size: (COVER_SIZE, COVER_SIZE),
                radius: 14.0
            }
        );
    }

    #[test]
    fn a_titleless_track_shows_its_player() {
        let s = state(vec![player(true, "", "")]);
        assert_eq!(
            bar_signature(&s),
            Some(BarSignature {
                playing: true,
                line: "vlc".to_owned(),
                cover: None
            })
        );
    }

    #[test]
    fn a_hostile_title_is_one_line_of_at_most_96_graphemes() {
        let title = format!("a\nb\r\nc\td\u{2028}e\u{2029}{}", "x\n".repeat(5_000));
        let s = state(vec![player(true, "", &title)]);
        let text = bar_signature(&s).expect("signature").line;
        assert_eq!(text.graphemes(true).count(), 96);
        assert!(text.starts_with("a b "), "{text:?}");
        assert!(text.ends_with('\u{2026}'));
        assert!(
            !text
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')),
            "{text:?}"
        );
        // The player's name takes the same rule.
        let mut nameless = player(true, "", "");
        nameless.identity = "v\nlc".to_owned();
        let s = state(vec![nameless]);
        assert_eq!(bar_signature(&s).expect("signature").line, "v lc");
        // Joiners stay: they shape words and emoji.
        let s = state(vec![player(true, "", "a\u{200C}b\u{200D}c")]);
        assert_eq!(
            bar_signature(&s).expect("signature").line,
            "a\u{200C}b\u{200D}c"
        );
    }

    #[test]
    fn the_subtitle_keeps_a_shorter_cut_of_the_line() {
        let s = state(vec![player(true, "", &"x".repeat(200))]);
        let face = with(&s, |cx| Media.face(cx)).expect("a face");
        let text = face.text.expect("text");
        assert_eq!(text.graphemes(true).count(), 32);
        assert!(text.ends_with('\u{2026}'));
    }

    #[test]
    fn position_does_not_change_what_the_bar_draws_but_the_cover_and_state_do() {
        let a = state(vec![player(true, "A", "T")]);
        let mut b = a.clone();
        b.players[0].position_ms = 60_000;
        assert_eq!(bar_signature(&a), bar_signature(&b));
        b.cover = Some(PixmapId(3));
        assert_ne!(bar_signature(&a), bar_signature(&b));
        let mut c = a.clone();
        c.players[0].playing = false;
        assert_ne!(bar_signature(&a), bar_signature(&c));
    }

    #[test]
    fn the_open_area_opens_the_page_and_the_button_plays_or_pauses() {
        let s = state(vec![player(true, "A", "T")]);
        let on = |key, gesture| with(&s, |cx| Media.activate(&PieceInput { key, gesture, cx }));
        let toggle = PieceAction::Media(MediaCommand::PlayPause);
        assert_eq!(
            on(key(), Gesture::Primary),
            PieceAction::OpenPage(PageId::MEDIA)
        );
        assert_eq!(on(pause_key(), Gesture::Primary), toggle);
        assert_eq!(on(key(), Gesture::Middle), toggle);
        assert_eq!(on(pause_key(), Gesture::Middle), toggle);
        for node in [key(), pause_key()] {
            for gesture in [
                Gesture::Context,
                Gesture::Scroll(Axis::Vertical, 1),
                Gesture::Scroll(Axis::Horizontal, -1),
            ] {
                assert_eq!(on(node, gesture), PieceAction::None);
            }
        }
        for other in ["media-now", "media-waves", "other"] {
            for gesture in [Gesture::Primary, Gesture::Middle] {
                assert_eq!(on(Key::named(other), gesture), PieceAction::None);
            }
        }
        // A stale node of a bar whose player left asks for nothing.
        let none = MediaState::default();
        for node in [key(), pause_key()] {
            for gesture in [Gesture::Primary, Gesture::Middle] {
                let action = with(&none, |cx| {
                    Media.activate(&PieceInput {
                        key: node,
                        gesture,
                        cx,
                    })
                });
                assert_eq!(action, PieceAction::None);
            }
        }
    }

    #[test]
    fn both_controls_have_an_accessible_name() {
        let s = state(vec![player(false, "A", "T")]);
        let name = |s: &MediaState, node| with(s, |cx| Media::label(node, cx));
        assert_eq!(name(&s, key()), Some(copy::bar_media_name("A - T", false)));
        assert_eq!(name(&s, pause_key()), Some(copy::MEDIA_PLAY.to_owned()));
        let playing = state(vec![player(true, "A", "T")]);
        assert_eq!(
            name(&playing, pause_key()),
            Some(copy::MEDIA_PAUSE.to_owned())
        );
        assert_eq!(name(&s, Key::named("media-waves")), None);
        assert_eq!(name(&MediaState::default(), key()), None);
        assert_eq!(name(&MediaState::default(), pause_key()), None);
    }
}
