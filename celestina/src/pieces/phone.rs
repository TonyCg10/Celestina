//! The Phone piece (PHONE-BAR-1): the author's phone as a capsule of its
//! own after the Now Bar, with what it plays, a play-pause button and
//! Magnetita's two mirror buttons, `"Pantalla completa"` and `"Una app"`. The
//! disc and the title open Magnetita. It draws nothing while no phone is
//! connected, which is also what a duty that is off reads. Without a player,
//! or when the bar has no room for the whole capsule, [`compact`] is drawn:
//! the disc and the mirror buttons.

use celestina_paint::{Role, Weight};
use celestina_shell::{
    media::now_playing_line,
    phone::{Media, Phone as Device, PhoneState},
};
use celestina_ui::{view, Key, Plate, View};
use taffy::JustifyContent;

use super::{
    BarCx, Face, Gesture, PageEntry, PageId, Piece, PieceAction, PieceId, PieceInput, SheetKind,
};
use crate::{
    copy,
    island::{
        pages::{
            media::{flat_line, MARQUEE_GRAPHEMES},
            phone::Phone as Page,
        },
        state::CAPSULE_H,
        view::{centred, text_style},
    },
    notifications::banners::line,
    phone::PhoneAction,
};

/// The open area's height and a button's side; both are round.
const BUTTON: f32 = 32.0;
/// The disc that stands for the phone, and its glyph.
const DISC: f32 = 28.0;
const DISC_ICON: f32 = 16.0;
/// The title's fixed width.
const TITLE_W: f32 = 132.0;
/// The space between the disc and the title, and after the title.
const OPEN_GAP: f32 = 8.0;
const OPEN_TAIL: f32 = 10.0;
/// A button's glyph.
const GLYPH: f32 = 16.0;
/// The rule between the player and the mirror buttons.
const RULE_H: f32 = 20.0;
/// The space between two of the capsule's parts, and at its ends.
const GAP: f32 = 4.0;
const PAD: f32 = 2.0;
/// The open area with a player: its padding, the disc, the title.
const OPEN_W: f32 = PAD + DISC + OPEN_GAP + TITLE_W + OPEN_TAIL;
/// The rule and the two mirror buttons, with the gap before each.
const MIRROR_W: f32 = GAP + 1.0 + 2.0 * (GAP + BUTTON);
/// The whole capsule and the compact one: their parts are fixed, so the bar
/// places them without measuring.
pub const FULL_W: f32 = PAD + OPEN_W + GAP + BUTTON + MIRROR_W + PAD;
pub const COMPACT_W: f32 = PAD + BUTTON + MIRROR_W + PAD;

/// The Phone piece.
#[derive(Clone, Copy, Debug)]
pub struct Phone;

/// The disc, with the title when a player is listed: opens Magnetita.
#[must_use]
pub fn open_key() -> Key {
    Key::named("phone-open")
}

/// The play-pause button.
#[must_use]
pub fn play_key() -> Key {
    Key::named("phone-play")
}

/// `"Pantalla completa"`, or `"Detener el espejo"` while the mirror runs.
#[must_use]
pub fn mirror_key() -> Key {
    Key::named("phone-mirror")
}

/// `"Una app"`: its menu.
#[must_use]
pub fn apps_key() -> Key {
    Key::named("phone-apps")
}

/// What plays, on one line: `"Artist - Title"`, else the player's name.
fn playing_line(media: &Media) -> String {
    let line = now_playing_line(&media.artist, &media.title);
    flat_line(
        if line.is_empty() {
            &media.player
        } else {
            &line
        },
        MARQUEE_GRAPHEMES,
    )
}

fn round(key: Key, size: f32) -> View {
    let mut node = centred(view::row(key))
        .size(size, size)
        .radius(size / 2.0)
        .interactive()
        .plate(Plate::Piece)
        .focusable();
    node.style.justify_content = JustifyContent::CENTER;
    node
}

fn disc() -> View {
    let mut disc = centred(view::row(Key::named("phone-disc")))
        .size(DISC, DISC)
        .radius(DISC / 2.0)
        .fill(Role::ControlFill);
    disc.style.justify_content = JustifyContent::CENTER;
    disc.child(
        view::icon(Key::named("phone-disc-icon"), "phone", DISC_ICON).tint(Role::GlyphDevice),
    )
}

/// The two mirror buttons after their rule.
fn mirror_buttons(phone: &Device) -> [View; 3] {
    let active = phone.mirror.active();
    let rule = view::row(Key::named("phone-rule"))
        .size(1.0, RULE_H)
        .fill(Role::Divider);
    let mut mirror = round(mirror_key(), BUTTON)
        .label(if active {
            copy::PHONE_MIRROR_STOP
        } else {
            copy::PHONE_MIRROR_FULL
        })
        .child(
            view::icon(Key::named("phone-mirror-icon"), "monitor", GLYPH).tint(if active {
                Role::AccentInk
            } else {
                Role::TextHi
            }),
        );
    if active {
        mirror = mirror.fill(Role::Accent);
    }
    let apps = round(apps_key(), BUTTON)
        .label(copy::PHONE_MIRROR_APP)
        .child(view::icon(Key::named("phone-apps-icon"), "app-window", GLYPH).tint(Role::TextHi));
    [rule, mirror, apps]
}

/// The capsule's row, `w` wide, around `children`.
fn row(w: f32, children: impl IntoIterator<Item = View>) -> View {
    centred(view::row(Key::named("phone-capsule")))
        .size(w, CAPSULE_H)
        .padding_xy(PAD, 0.0)
        .gap(GAP)
        .children(children)
}

/// The width of what [`Phone::bar`] draws for `cx`: [`FULL_W`] with a
/// player, [`COMPACT_W`] without, `0.0` without a phone.
#[must_use]
pub fn width(cx: &BarCx<'_>) -> f32 {
    match cx.phone {
        PhoneState::Absent => 0.0,
        PhoneState::Present(phone) if phone.media.is_some() => FULL_W,
        PhoneState::Present(_) => COMPACT_W,
    }
}

/// The capsule without the player: the disc and the mirror buttons. What the
/// bar draws when the whole capsule has no room. `None` without a phone.
#[must_use]
pub fn compact(cx: &BarCx<'_>) -> Option<View> {
    let PhoneState::Present(phone) = cx.phone else {
        return None;
    };
    let open = round(open_key(), BUTTON)
        .label(copy::PHONE_OPEN_MAGNETITA)
        .child(disc());
    Some(row(
        COMPACT_W,
        std::iter::once(open).chain(mirror_buttons(phone)),
    ))
}

impl Piece for Phone {
    fn id(&self) -> PieceId {
        PieceId("phone")
    }

    fn name(&self) -> &'static str {
        copy::PAGE_PHONE
    }

    /// The whole capsule while a player is listed, else [`compact`].
    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        let PhoneState::Present(phone) = cx.phone else {
            return None;
        };
        let Some(media) = &phone.media else {
            return compact(cx);
        };
        let size = cx.theme.type_scale.body;
        let title = view::marquee(
            Key::named("phone-line"),
            &playing_line(media),
            text_style(
                size,
                Weight::Regular,
                false,
                if media.playing {
                    Role::TextHi
                } else {
                    Role::TextLo
                },
            ),
            media.playing,
        )
        .size(TITLE_W, line(size));
        let mut open = centred(view::row(open_key()))
            .size(OPEN_W, BUTTON)
            .gap(OPEN_GAP)
            .radius(BUTTON / 2.0)
            .interactive()
            .plate(Plate::Piece)
            .focusable()
            .label(copy::PHONE_OPEN_MAGNETITA)
            .child(disc())
            .child(title);
        open.style.padding.left = taffy::LengthPercentage::length(PAD);
        open.style.padding.right = taffy::LengthPercentage::length(OPEN_TAIL);
        let play = round(play_key(), BUTTON)
            .label(if media.playing {
                copy::MEDIA_PAUSE
            } else {
                copy::MEDIA_PLAY
            })
            .child(
                view::icon(
                    Key::named("phone-play-icon"),
                    super::media::button_glyph(media.playing),
                    GLYPH,
                )
                .tint(Role::TextHi),
            );
        Some(row(
            FULL_W,
            [open, play].into_iter().chain(mirror_buttons(phone)),
        ))
    }

    /// The page's subtitle: the phone glyph (the charging battery while it
    /// charges) and what the capsule shows playing; the charge is on the page.
    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        let PhoneState::Present(phone) = cx.phone else {
            return Face::of_page(PageId::PHONE, None);
        };
        Some(Face {
            icon: if phone.charging {
                "battery-charging"
            } else {
                "phone"
            },
            text: phone.media.as_ref().map(playing_line),
        })
    }

    /// The Phone page stays: `island open phone` and the page's media
    /// buttons still reach it.
    fn page(&self) -> Option<PageEntry> {
        Some(PageEntry {
            id: PageId::PHONE,
            view: &Page,
        })
    }

    /// Primary: the disc and title open Magnetita, the buttons do what they
    /// show. Middle anywhere plays or pauses while a player is listed.
    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        let PhoneState::Present(phone) = input.cx.phone else {
            return PieceAction::None;
        };
        let key = input.key;
        let ours = [open_key(), play_key(), mirror_key(), apps_key()].contains(&key);
        match input.gesture {
            Gesture::Middle if ours && phone.media.is_some() => {
                PieceAction::Phone(PhoneAction::PlayPause)
            }
            Gesture::Primary if key == open_key() => PieceAction::Phone(PhoneAction::OpenMagnetita),
            Gesture::Primary if key == play_key() && phone.media.is_some() => {
                PieceAction::Phone(PhoneAction::PlayPause)
            }
            Gesture::Primary if key == mirror_key() => PieceAction::Phone(PhoneAction::Mirror),
            Gesture::Primary if key == apps_key() => PieceAction::Sheet(SheetKind::PhoneApps),
            _ => PieceAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::Theme;
    use celestina_ui::ViewKind;
    use unicode_segmentation::UnicodeSegmentation;

    use super::*;
    use crate::{
        island::pages::NameOwner,
        pieces::{piece, tests_support::phone_device as device, Axis},
    };

    fn with<R>(phone: &PhoneState, f: impl FnOnce(&BarCx<'_>) -> R) -> R {
        let theme = Theme::dark();
        let owners = NameOwner::default();
        f(&BarCx {
            storage: &crate::pieces::NO_STORAGE,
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
            phone,
            sysmon: None,
            weather: None,
            today: None,
            clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
            connectivity: &crate::connectivity::state::ConnectivityState::default(),
            levels: crate::pieces::Levels::default(),
            media: &crate::island::pages::media::NO_MEDIA,
            updates: &crate::pieces::NO_UPDATES,
            recording: None,
        })
    }

    fn keys(v: &View) -> Vec<Key> {
        let mut out = Vec::new();
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            out.push(n.key);
            stack.extend(n.children.iter().rev());
        }
        out
    }

    fn texts(v: &View) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            if let ViewKind::Text { text, .. } | ViewKind::Marquee { text, .. } = &n.kind {
                out.push(text.clone());
            }
            stack.extend(n.children.iter().rev());
        }
        out
    }

    fn node(v: &View, key: Key) -> &View {
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            if n.key == key {
                return n;
            }
            stack.extend(n.children.iter());
        }
        panic!("no node {key:?}")
    }

    fn playing(playing: bool) -> PhoneState {
        let PhoneState::Present(mut phone) = device(Some(80), false) else {
            unreachable!()
        };
        phone.media = Some(Media {
            player: "Spotify".to_owned(),
            artist: "Artist".to_owned(),
            title: "Title".to_owned(),
            playing,
            can_pause: true,
            can_next: true,
            can_previous: true,
        });
        PhoneState::Present(phone)
    }

    fn mirroring(adb_ready: bool) -> PhoneState {
        let PhoneState::Present(mut phone) = device(Some(80), false) else {
            unreachable!()
        };
        phone.mirror = celestina_shell::phone::MirrorView::from_properties(
            "mirroring",
            "streaming",
            adb_ready,
        );
        PhoneState::Present(phone)
    }

    #[test]
    fn without_a_phone_the_piece_draws_nothing() {
        assert!(with(&PhoneState::Absent, |cx| Phone.bar(cx)).is_none());
        assert!(with(&PhoneState::Absent, compact).is_none());
        assert_eq!(with(&PhoneState::Absent, width), 0.0);
    }

    #[test]
    fn a_player_fills_the_whole_capsule() {
        let v = with(&playing(true), |cx| Phone.bar(cx)).expect("phone");
        let ks = keys(&v);
        for k in [open_key(), play_key(), mirror_key(), apps_key()] {
            assert!(ks.contains(&k), "{k:?}");
            assert!(node(&v, k).interactive && node(&v, k).focusable, "{k:?}");
        }
        assert_eq!(texts(&v), ["Artist - Title"]);
        assert_eq!(with(&playing(true), width), FULL_W);
        assert!((FULL_W - 297.0).abs() < 0.5 && (COMPACT_W - 113.0).abs() < 0.5);
    }

    #[test]
    fn without_a_player_the_capsule_is_compact() {
        let v = with(&device(Some(80), false), |cx| Phone.bar(cx)).expect("phone");
        let ks = keys(&v);
        assert!(!ks.contains(&play_key()));
        assert!(ks.contains(&open_key()) && ks.contains(&mirror_key()) && ks.contains(&apps_key()));
        assert!(texts(&v).is_empty());
        assert_eq!(with(&device(None, false), width), COMPACT_W);
    }

    #[test]
    fn the_buttons_carry_their_labels() {
        let v = with(&playing(true), |cx| Phone.bar(cx)).expect("phone");
        let label = |k| node(&v, k).label.as_ref().map(|l| l.as_str().to_owned());
        assert_eq!(
            label(open_key()).as_deref(),
            Some(copy::PHONE_OPEN_MAGNETITA)
        );
        assert_eq!(label(play_key()).as_deref(), Some(copy::MEDIA_PAUSE));
        assert_eq!(
            label(mirror_key()).as_deref(),
            Some(copy::PHONE_MIRROR_FULL)
        );
        assert_eq!(label(apps_key()).as_deref(), Some(copy::PHONE_MIRROR_APP));
        let on = with(&mirroring(true), |cx| Phone.bar(cx)).expect("phone");
        let mirror = node(&on, mirror_key());
        assert_eq!(
            mirror.label.as_ref().map(|l| l.as_str()),
            Some(copy::PHONE_MIRROR_STOP)
        );
        assert!(
            matches!(
                mirror.kind,
                ViewKind::Box {
                    fill: Some(Role::Accent),
                    ..
                }
            ),
            "accent while it runs"
        );
    }

    #[test]
    fn a_hostile_title_is_cut_to_one_line() {
        let PhoneState::Present(mut phone) = playing(true) else {
            unreachable!()
        };
        if let Some(media) = phone.media.as_mut() {
            media.title = "😀\u{202e}\n".repeat(400);
        }
        let v = with(&PhoneState::Present(phone), |cx| Phone.bar(cx)).expect("phone");
        let [line] = texts(&v).try_into().expect("one line");
        assert!(!line.contains('\n'));
        assert!(line.graphemes(true).count() <= MARQUEE_GRAPHEMES + 1);
    }

    fn act(state: &PhoneState, key: Key, gesture: Gesture) -> PieceAction {
        with(state, |cx| Phone.activate(&PieceInput { key, gesture, cx }))
    }

    #[test]
    fn each_part_asks_for_its_own_action() {
        let s = playing(true);
        let p = |a| PieceAction::Phone(a);
        assert_eq!(
            act(&s, open_key(), Gesture::Primary),
            p(PhoneAction::OpenMagnetita)
        );
        assert_eq!(
            act(&s, play_key(), Gesture::Primary),
            p(PhoneAction::PlayPause)
        );
        assert_eq!(
            act(&s, mirror_key(), Gesture::Primary),
            p(PhoneAction::Mirror)
        );
        assert_eq!(
            act(&s, apps_key(), Gesture::Primary),
            PieceAction::Sheet(SheetKind::PhoneApps)
        );
        for k in [open_key(), play_key(), mirror_key(), apps_key()] {
            assert_eq!(
                act(&s, k, Gesture::Middle),
                p(PhoneAction::PlayPause),
                "{k:?}"
            );
            for g in [Gesture::Context, Gesture::Scroll(Axis::Vertical, 1)] {
                assert_eq!(act(&s, k, g), PieceAction::None);
            }
        }
        let bare = device(Some(80), false);
        assert_eq!(act(&bare, open_key(), Gesture::Middle), PieceAction::None);
        assert_eq!(act(&bare, play_key(), Gesture::Primary), PieceAction::None);
        assert_eq!(
            act(&PhoneState::Absent, mirror_key(), Gesture::Primary),
            PieceAction::None
        );
    }

    #[test]
    fn the_face_says_what_the_capsule_plays() {
        let face = with(&playing(true), |cx| Phone.face(cx)).expect("face");
        assert_eq!(face.text.as_deref(), Some("Artist - Title"));
        let bare = with(&device(Some(80), true), |cx| Phone.face(cx)).expect("face");
        assert_eq!((bare.icon, bare.text), ("battery-charging", None));
    }

    #[test]
    fn the_piece_keeps_its_page_and_the_table_finds_it() {
        assert_eq!(Phone.page().map(|e| e.id), Some(PageId::PHONE));
        assert_eq!(
            piece("phone").map(|p| p.id().as_str()),
            Some("phone"),
            "registered in the table"
        );
    }
}
