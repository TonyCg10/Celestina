//! The live piece (CEL-D-049): the Island's "En vivo" page, first among the
//! tabs, and the capsules of the activities the bar has no other piece for
//! (CEL-D-050): each its own, before the end zone (CEL-D-052). No layout names
//! it.

use celestina_paint::{Role, Theme, Weight};
use celestina_shell::live::{Activity, Kind};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Justify, Key, View};

use super::{
    conn_glyph, BarCx, Face, Gesture, PageEntry, PageId, Piece, PieceAction, PieceId, PieceInput,
};
use crate::{
    bar::PIECE_GAP,
    copy,
    island::{
        live::view::{glyph, kind_icon, name_of, progress_line, ring},
        pages::live::LivePage,
        state::{CAPSULE_H, PILL_H},
        view::{centred, text_style},
    },
};

/// The id the capsules' piece answers to.
pub const PIECE_ID: &str = "live";

/// The most of these capsules the bar holds, each in a zone of its own: the
/// cap of the `bar_live_max` setting.
pub const MAX_CAPSULES: usize = 4;

/// The capsule's padding around its pill, and the pill's around its content,
/// logical px, as the approved preview draws them.
const PAD: f32 = 6.0;
const PILL_PAD: f32 = 8.0;
/// Between the mark and the figures.
const GAP: f32 = 8.0;
/// The progress line's height and its distance from the capsule's bottom.
const LINE_H: f32 = 3.0;
const LINE_BOTTOM: f32 = 2.0;
/// The room the figures get, in ems of their size: "100 %" and "59 min 59 s",
/// the widest of each, so the capsule keeps its width as they change.
const PERCENT_EMS: f32 = 3.0;
const TIME_EMS: f32 = 5.7;

/// The live piece.
#[derive(Clone, Copy, Debug)]
pub struct Live;

/// Whether this piece draws the capsule of `kind`; music, a recording and a
/// received file have their own.
#[must_use]
pub fn draws(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Scan | Kind::Eject | Kind::Progress | Kind::Command | Kind::Restart
    )
}

/// The capsule of activity `id`.
#[must_use]
pub fn key(id: u64) -> Key {
    Key::indexed("bar-live", id)
}

/// The figures of `activity`'s capsule: its percentage, or how long a command
/// has run. Never its title, which its menu has.
fn figures(activity: &Activity) -> Option<String> {
    match (activity.kind, activity.progress) {
        (_, Some(percent)) => Some(copy::osd_percent(percent.min(100))),
        (Kind::Command, None) if runs(activity) => Some(activity.detail.clone()),
        _ => None,
    }
}

/// Whether `activity` is still under way: an ended command and a restart that
/// waits for the person are not, so no ring stands for them.
fn runs(activity: &Activity) -> bool {
    match activity.kind {
        Kind::Command => !copy::is_live_command_done(&activity.title),
        kind => kind != Kind::Restart,
    }
}

/// The room of `activity`'s figures, logical px; `0.0` without any.
fn figures_w(activity: &Activity, theme: &Theme) -> f32 {
    let ems = match (figures(activity), activity.progress) {
        (None, _) => 0.0,
        (_, Some(_)) => PERCENT_EMS,
        (_, None) => TIME_EMS,
    };
    (ems * theme.type_scale.body).ceil()
}

/// The width of `activity`'s capsule: fixed for what it shows, so neither it
/// nor its neighbours move as the figures change.
#[must_use]
pub fn width(activity: &Activity, theme: &Theme) -> f32 {
    let figures = match figures_w(activity, theme) {
        w if w > 0.0 => GAP + w,
        _ => 0.0,
    };
    2.0 * (PAD + PILL_PAD) + icon::MD + figures
}

/// What fills `activity`'s capsule: its pill and, with a percentage, the
/// progress line under it.
fn capsule(activity: &Activity, cx: &BarCx<'_>) -> View {
    let theme = cx.theme;
    let w = width(activity, theme);
    // Steady: the bar is not built again for a pulse.
    let mark = if runs(activity) {
        ring(activity, 1.0)
    } else {
        glyph(activity, 1.0)
    };
    let text = figures(activity).map(|figures| {
        view::text(
            Key::named("bar-live-text"),
            &figures,
            text_style(theme.type_scale.body, Weight::Semibold, true, Role::TextHi),
        )
        .elide()
        .width(figures_w(activity, theme))
    });
    let has_text = text.is_some();
    let mut pill = conn_glyph::tap(theme, key(activity.id), [mark.shrink(0.0)])
        .children(text)
        .gap(GAP)
        .padding_xy(PILL_PAD, 0.0)
        .size(w - 2.0 * PAD, PILL_H)
        .label(name_of(activity));
    if !has_text {
        pill = pill.justify(Justify::Center);
    }
    let inset = PAD + PILL_PAD;
    let line = activity.progress.map(|percent| {
        progress_line(percent, w - 2.0 * inset, LINE_H)
            .absolute(inset, CAPSULE_H - LINE_BOTTOM - LINE_H)
    });
    centred(view::row(Key::indexed("bar-live-capsule", activity.id)))
        .size(w, CAPSULE_H)
        .padding_xy(PAD, 0.0)
        .child(pill)
        .children(line)
}

impl Piece for Live {
    fn id(&self) -> PieceId {
        PieceId(PIECE_ID)
    }

    fn name(&self) -> &'static str {
        copy::PAGE_LIVE
    }

    /// One child per activity: the bar gives each a zone of its own.
    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        (!cx.live.is_empty()).then(|| {
            centred(view::row(Key::named("bar-live-row")))
                .gap(PIECE_GAP)
                .children(cx.live.iter().map(|activity| capsule(activity, cx)))
        })
    }

    fn page(&self) -> Option<PageEntry> {
        Some(PageEntry {
            id: PageId::LIVE,
            view: &LivePage,
        })
    }

    /// The first capsule's.
    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        cx.live.first().map(|activity| Face {
            icon: kind_icon(activity.kind),
            text: figures(activity),
        })
    }

    /// Primary opens the "En vivo" page.
    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        let ours = input.cx.live.iter().any(|a| key(a.id) == input.key);
        if ours && input.gesture == Gesture::Primary {
            PieceAction::OpenPage(PageId::LIVE)
        } else {
            PieceAction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_ui::ViewKind;

    use super::*;
    use crate::pieces::tests_support::{live_activity, with_state};

    fn texts(v: &View, out: &mut Vec<String>) {
        if let ViewKind::Text { text, .. } = &v.kind {
            out.push(text.clone());
        }
        for child in &v.children {
            texts(child, out);
        }
    }

    fn has(v: &View, key: Key) -> bool {
        v.key == key || v.children.iter().any(|child| has(child, key))
    }

    /// The texts, whether there is a ring and a line, and the width.
    fn shown(activity: &Activity) -> (Vec<String>, bool, bool, f32) {
        with_state(&Default::default(), |cx| {
            let v = capsule(activity, cx);
            let mut said = Vec::new();
            texts(&v, &mut said);
            (
                said,
                has(&v, Key::named("live-ring")),
                has(&v, Key::named("live-card-progress")),
                width(activity, cx.theme),
            )
        })
    }

    #[test]
    fn a_capsule_never_shows_the_title() {
        for kind in [
            Kind::Scan,
            Kind::Eject,
            Kind::Progress,
            Kind::Command,
            Kind::Restart,
        ] {
            assert!(draws(kind));
            for progress in [None, Some(42)] {
                let one = Activity {
                    progress,
                    ..live_activity(1, kind)
                };
                let (said, _, line, _) = shown(&one);
                assert!(!said.contains(&one.title), "{kind:?}: {said:?}");
                assert_eq!(line, progress.is_some(), "{kind:?}");
                if progress.is_some() {
                    assert_eq!(said, [copy::osd_percent(42)], "{kind:?}");
                }
            }
        }
    }

    #[test]
    fn without_a_percentage_it_says_the_time_or_nothing() {
        let mut command = live_activity(1, Kind::Command);
        command.detail = copy::live_duration(65_000);
        let (said, ring, line, _) = shown(&command);
        assert_eq!((said, ring, line), (vec![command.detail], true, false));
        // Ended, its result is its menu's.
        let mut done = live_activity(1, Kind::Command);
        done.title = copy::live_command_done("make");
        assert_eq!((shown(&done).0.len(), shown(&done).1), (0, false));
        let (said, ring, line, _) = shown(&live_activity(1, Kind::Eject));
        assert_eq!((said.len(), ring, line), (0, true, false));
    }

    #[test]
    fn the_width_holds_as_the_figures_change() {
        let at = |percent| {
            shown(&Activity {
                progress: Some(percent),
                ..live_activity(1, Kind::Progress)
            })
            .3
        };
        assert_eq!((at(0), at(42)), (at(100), at(100)));
        let after = |ms| {
            shown(&Activity {
                detail: copy::live_duration(ms),
                ..live_activity(1, Kind::Command)
            })
            .3
        };
        assert_eq!(after(5_000), after(3_599_000));
    }
}
