//! The card that asks for translation models under the address bar: their size and where they come from,
//! the download under way, and why one failed. State comes from `berilo_translate::Desk`.

use berilo_copy as copy;
use berilo_translate::{Reason, Shown, Step, Trouble};
use celestina_app::{
    controls::{button, ButtonKind},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, DrawPart, DrawShape, Ink, View};

use crate::kit::{centred, floating_card, text_style};

/// The progress bar's height.
const BAR: f32 = 4.0;
/// Between the card's lines, as the cards beside it have.
pub(crate) const GAP: f32 = 10.0;

pub fn k_card() -> Key {
    Key::named("models-card")
}
pub fn k_yes() -> Key {
    Key::named("models-yes")
}
pub fn k_no() -> Key {
    Key::named("models-no")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Download, change the rule, or try again.
    Yes,
    /// Not now, cancel or close.
    No,
}

pub fn clicked(key: Key) -> Option<Click> {
    [(k_yes(), Click::Yes), (k_no(), Click::No)]
        .into_iter()
        .find_map(|(k, click)| (k == key).then_some(click))
}

/// The card, hung at `at`, with the selects of `pair` while it asks.
pub fn view(
    shown: &Shown,
    pair: Option<View>,
    at: (f32, f32),
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    hung(k_card(), at, width, cx, |room| body(shown, pair, room, cx))
}

/// A card `width` wide at `at`, or as near as the window lets, around what
/// `body` makes for the room it is given.
pub(crate) fn hung(
    key: Key,
    at: (f32, f32),
    width: f32,
    cx: &ViewCx<'_>,
    body: impl FnOnce(f32) -> Vec<View>,
) -> View {
    let width = (width * cx.text_scale).min(cx.size.0 - 2.0 * cx.theme.spacing.sm);
    let pad = cx.theme.metrics.plate_padding + cx.theme.spacing.sm;
    let left = at.0.min(cx.size.0 - cx.theme.spacing.sm - width);
    floating_card(view::col(key), cx)
        .fades_in()
        .padding(pad)
        .gap(GAP)
        .width(width)
        .absolute(left.max(0.0), at.1)
        .children(body((width - 2.0 * pad).max(0.0)))
}

/// A card's buttons, at its end.
pub(crate) fn acts(buttons: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut row = centred(view::row(Key::named("models-acts")))
        .gap(cx.theme.spacing.sm)
        .children(buttons);
    row.style.justify_content = taffy::JustifyContent::FLEX_END;
    row.style.flex_wrap = taffy::FlexWrap::Wrap;
    row
}

/// The card's content `room` px wide, for a dialog that has its own frame.
/// `pair` chooses the languages asked about, so a rule's title leaves them
/// out.
pub fn body(shown: &Shown, pair: Option<View>, room: f32, cx: &ViewCx<'_>) -> Vec<View> {
    let size = cx.theme.type_scale;
    let mut words = Words::of(shown);
    let pair = pair.filter(|_| shown.step == Step::Asks);
    let ruled = matches!(shown.reason, Reason::Rule { .. });
    if pair.is_some() && ruled {
        copy::RULES_TITLE.clone_into(&mut words.title);
    }
    let text = |key, text: &str, size, weight, role| {
        view::text(Key::named(key), text, text_style(size, weight, role))
            .wrap()
            .max_width(room)
    };
    let warns = matches!(shown.step, Step::Failed(_));
    let ink = if warns { Role::Warning } else { Role::TextHi };
    let title = text(
        "models-title",
        &words.title,
        size.body,
        Weight::Semibold,
        ink,
    );
    let mut out = vec![title];
    if let Step::Downloading(done) = shown.step {
        out.push(bar(done as f32 / shown.bytes.max(1) as f32, room));
    }
    for (i, line) in words.lines.iter().enumerate() {
        let key = ["models-line", "models-more"][i.min(1)];
        out.push(text(
            key,
            line,
            size.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ));
    }
    if let Some(pair) = pair {
        // A rule is its pair: it comes before what it costs.
        let at = if ruled { 1 } else { out.len() };
        out.insert(at, pair);
    }
    let no = button(k_no(), words.no, ButtonKind::Cancel, true, cx);
    let yes = words.yes;
    let yes = yes.map(|yes| button(k_yes(), &yes, ButtonKind::Main, true, cx));
    out.push(acts([no].into_iter().chain(yes).collect(), cx));
    out
}

struct Words {
    title: String,
    lines: Vec<String>,
    no: &'static str,
    yes: Option<String>,
}

impl Words {
    fn of(shown: &Shown) -> Self {
        let (from, to) = (
            copy::language(shown.from.code()),
            copy::language(shown.to.code()),
        );
        match shown.step {
            Step::Asks => Self::asks(shown, from, to),
            Step::Downloading(done) => Self {
                title: copy::models_downloading(done, shown.bytes),
                lines: Vec::new(),
                no: copy::MODELS_CANCEL,
                yes: None,
            },
            Step::Failed(trouble) => {
                let ruled = shown.reason != Reason::Page && trouble.passes();
                let (title, line) = match trouble {
                    Trouble::Wrong => (copy::MODELS_WRONG, copy::MODELS_WRONG_DETAIL.to_owned()),
                    Trouble::Disk => (copy::MODELS_DISK, copy::MODELS_DISK_DETAIL.to_owned()),
                    Trouble::Offline => (copy::MODELS_OFFLINE, copy::models_page_stays(from)),
                    Trouble::Server | Trouble::Refused => {
                        (copy::MODELS_SERVER, copy::models_page_stays(from))
                    }
                };
                let line = if ruled {
                    copy::models_rule_waits(from)
                } else {
                    line
                };
                Self {
                    title: title.to_owned(),
                    lines: vec![line],
                    no: copy::MODELS_CLOSE,
                    yes: Some(copy::MODELS_RETRY.to_owned()),
                }
            }
        }
    }

    fn asks(shown: &Shown, from: &str, to: &str) -> Self {
        let bytes = shown.bytes;
        if let Reason::Rule { replaces } = shown.reason {
            let mut lines = Vec::new();
            if let Some(now) = replaces {
                lines.push(copy::rule_changes(from, copy::language(now.code()), to));
            }
            if shown.missing > 0 {
                lines.push(copy::rule_downloads(shown.missing, bytes));
            }
            let yes = match (replaces, shown.missing) {
                (Some(_), 0) => copy::RULE_CHANGE,
                (Some(_), _) => copy::RULE_CHANGE_AND_DOWNLOAD,
                (None, _) => copy::RULE_ADD_AND_DOWNLOAD,
            };
            return Self {
                title: copy::rule_title(from, to),
                lines,
                no: copy::MODELS_CANCEL,
                yes: Some(yes.to_owned()),
            };
        }
        let (title, line, yes) = if shown.models > 1 {
            (
                copy::models_ask_between(from, to),
                copy::models_through_english(shown.missing, bytes),
                copy::MODELS_DOWNLOAD.to_owned(),
            )
        } else {
            (
                copy::models_ask(to),
                copy::models_first_time(from, to, bytes),
                copy::models_download(bytes),
            )
        };
        Self {
            title,
            lines: vec![line],
            no: copy::MODELS_NOT_NOW,
            yes: Some(yes),
        }
    }
}

/// `of` from 0 to 1 of `width`.
pub(crate) fn bar(of: f32, width: f32) -> View {
    let part = |key, width: f32, role| {
        view::draw(
            Key::named(key),
            vec![DrawPart {
                shape: DrawShape::Plate { radius: BAR / 2.0 },
                ink: Ink::of(role),
            }],
        )
        .size(width, BAR)
    };
    part("models-track", width, Role::ControlFill).child(part(
        "models-done",
        (width * of.clamp(0.0, 1.0)).floor(),
        Role::Accent,
    ))
}

#[cfg(test)]
pub(crate) mod testing {
    use celestina_app::{ControlSurface, SurfaceLook};
    use celestina_paint::Theme;
    use celestina_ui::Tree;

    use super::*;

    pub(crate) const WIDTH: f32 = 440.0;

    /// A window of `size` with what `card` makes in it.
    pub(crate) fn drawn(
        theme: &Theme,
        size: (f32, f32),
        card: impl FnOnce(&ViewCx<'_>) -> View,
    ) -> View {
        let look = SurfaceLook {
            theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let tree = Tree::new(false, theme);
        let now = std::time::Instant::now();
        ControlSurface::new().build(&look, &tree, now, |cx: &ViewCx<'_>| {
            view::row(Key::named("window"))
                .size(size.0, size.1)
                .child(card(cx))
        })
    }
}

#[cfg(test)]
mod tests {
    use berilo_translate::Lang;
    use celestina_app::controls::testing::{
        fit::{check_fit, FitFault, FIT_SIZES},
        laid_out, rect_of, texts,
    };
    use celestina_paint::Theme;

    use super::*;

    fn shown(reason: Reason, step: Step) -> Shown {
        Shown {
            from: Lang::ENGLISH,
            to: Lang::SPANISH,
            reason,
            missing: 1,
            models: 1,
            bytes: 36_576_277,
            step,
        }
    }

    fn drawn(shown: &Shown, theme: &Theme, size: (f32, f32)) -> View {
        testing::drawn(theme, size, |cx| {
            let pair = crate::translate_card::pair(shown.from, shown.to, cx);
            let pair = (shown.models == 1).then_some(pair);
            view(shown, pair, (54.0, 52.0), testing::WIDTH, cx)
        })
    }

    fn words(shown: &Shown) -> Vec<String> {
        let mut out = Vec::new();
        texts(&drawn(shown, &Theme::dark(), (1248.0, 768.0)), &mut out);
        out
    }

    fn every() -> Vec<Shown> {
        let french = Lang::of("fr");
        let steps = [
            Step::Asks,
            Step::Downloading(24_000_000),
            Step::Failed(Trouble::Offline),
            Step::Failed(Trouble::Server),
            Step::Failed(Trouble::Refused),
            Step::Failed(Trouble::Wrong),
            Step::Failed(Trouble::Disk),
        ];
        let reasons = [
            Reason::Page,
            Reason::Rule { replaces: None },
            Reason::Rule { replaces: french },
        ];
        let of = |reason| steps.map(|step| shown(reason, step));
        reasons.into_iter().flat_map(of).collect()
    }

    #[test]
    fn the_question_says_the_size_and_where_it_comes_from() {
        let bytes = shown(Reason::Page, Step::Asks).bytes;
        let (en, es) = (copy::language("en"), copy::language("es"));
        let said = words(&shown(Reason::Page, Step::Asks));
        let first = copy::models_first_time(en, es, bytes);
        assert!(first.contains("37 MB") && first.contains("Mozilla"));
        assert_eq!(
            said,
            [
                copy::models_ask(es),
                first,
                copy::from_language(en),
                copy::to_language(es),
                copy::MODELS_NOT_NOW.to_owned(),
                copy::models_download(bytes),
            ]
        );
        let two = Shown {
            models: 2,
            missing: 2,
            bytes: 73_776_588,
            ..shown(Reason::Page, Step::Asks)
        };
        let line = copy::models_through_english(2, two.bytes);
        assert!(line.contains("74 MB") && words(&two).contains(&line));
    }

    #[test]
    fn a_rule_says_what_it_changes_and_downloads() {
        let (en, es, fr) = (
            copy::language("en"),
            copy::language("es"),
            copy::language("fr"),
        );
        let change = Reason::Rule {
            replaces: Lang::of("fr"),
        };
        let changes = copy::rule_changes(en, fr, es);
        let asks = shown(change, Step::Asks);
        let said = words(&asks);
        assert!(said.contains(&changes) && said.contains(&copy::rule_downloads(1, asks.bytes)));
        let ready = Shown {
            missing: 0,
            bytes: 0,
            ..asks
        };
        let said = words(&ready);
        assert!(said.iter().any(|w| w == copy::RULE_CHANGE) && said.contains(&changes));
        assert!(!said.iter().any(|w| w.contains("MB")));
        let offline = Step::Failed(Trouble::Offline);
        let said = words(&shown(Reason::Rule { replaces: None }, offline));
        assert!(said.contains(&copy::models_rule_waits(en)));
    }

    #[test]
    fn a_download_shows_how_far_it_is() {
        let of = shown(Reason::Page, Step::Downloading(18_288_139));
        let said = words(&of);
        let title = copy::models_downloading(18_288_139, of.bytes);
        assert!(title.contains("18 de 37 MB"));
        assert_eq!(said, [title, copy::MODELS_CANCEL.to_owned()]);
        let size = (1248.0, 768.0);
        let tree = laid_out(drawn(&of, &Theme::dark(), size), size);
        let (track, done) = (
            rect_of(&tree, Key::named("models-track")),
            rect_of(&tree, Key::named("models-done")),
        );
        assert!((done.w - track.w / 2.0).abs() <= 1.0, "{done:?} {track:?}");
    }

    #[test]
    fn every_state_fits_the_window() {
        for shown in every() {
            let build = |theme: &Theme, size| drawn(&shown, theme, size);
            let mut faults = check_fit(&build, FIT_SIZES[0]);
            // The card stands alone here: the empty side is the page's.
            faults.retain(|at| !matches!(at, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
            assert_eq!(faults, vec![], "{shown:?}");
        }
    }

    #[test]
    fn only_its_buttons_are_clicks() {
        assert_eq!(clicked(k_yes()), Some(Click::Yes));
        assert_eq!(clicked(k_no()), Some(Click::No));
        assert_eq!(clicked(k_card()), None);
    }
}
