//! The translation card under the address bar: the offer with its two languages, the page being translated,
//! the page translated with `"Ver original"` and the rule's switch, and why it failed. The question for
//! models that are missing is [`crate::models_card`]'s. State comes from `berilo_translate::Page`.

use berilo_copy as copy;
use berilo_translate::{Card, Fault, Lang, Route, Stage};
use celestina_app::{
    controls::{button, check_capsule, select, ButtonKind},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use crate::{
    kit::{centred, text_style},
    models_card::{acts, bar, hung, GAP},
};

pub fn k_card() -> Key {
    Key::named("translate-card")
}
/// The language select of the card at this end of the pair.
pub fn k_pick(end: End) -> Key {
    Key::indexed("translate-pick", end as u64)
}
pub fn k_translate() -> Key {
    Key::named("translate-go")
}
pub fn k_never() -> Key {
    Key::named("translate-never")
}
pub fn k_original() -> Key {
    Key::named("translate-original")
}
pub fn k_always() -> Key {
    Key::named("translate-always")
}
pub fn k_close() -> Key {
    Key::named("translate-close")
}
pub fn k_cancel() -> Key {
    Key::named("translate-cancel")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    From,
    To,
}

/// What a language picked from a menu is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// An end of the card's pair.
    Card(End),
    /// An end of the pair in the dialog that adds a rule.
    Rule(End),
    /// The target of the rule of this language.
    Into(Lang),
    /// One more language that is never offered.
    Never,
    /// The language pages without a rule are offered in.
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Translate, or try again.
    Translate,
    /// Choose the language of this end.
    Pick(End),
    /// Never offer this language.
    Never,
    Original,
    /// The rule's switch.
    Always,
    /// Not now, or close.
    Close,
    /// Stop a translation under way.
    Cancel,
}

pub fn clicked(key: Key) -> Option<Click> {
    [
        (k_translate(), Click::Translate),
        (k_pick(End::From), Click::Pick(End::From)),
        (k_pick(End::To), Click::Pick(End::To)),
        (k_never(), Click::Never),
        (k_original(), Click::Original),
        (k_always(), Click::Always),
        (k_close(), Click::Close),
        (k_cancel(), Click::Cancel),
    ]
    .into_iter()
    .find_map(|(k, click)| (k == key).then_some(click))
}

/// The languages the end `end` of `pair` may change to, by their names:
/// those with models to or from the other end, and the other end itself when
/// the two can be turned around.
pub fn choices(end: End, (from, to): (Lang, Lang)) -> Vec<Lang> {
    let can = |lang: &Lang| match end {
        _ if *lang == from || *lang == to => Route::between(to, from).is_some(),
        End::From => Route::between(*lang, to).is_some(),
        End::To => Route::between(from, *lang).is_some(),
    };
    let mut all: Vec<Lang> = Lang::all().filter(can).collect();
    by_name(&mut all);
    all
}

/// Sorts languages as their names read.
pub fn by_name(all: &mut [Lang]) {
    all.sort_by_cached_key(|lang| berilo_settings::fold(copy::language(lang.code())));
}

/// `pair` with `lang` at the end `end`; the other end's language turns it
/// around.
pub fn changed(end: End, lang: Lang, (from, to): (Lang, Lang)) -> (Lang, Lang) {
    match end {
        End::From if lang == to => (to, from),
        End::To if lang == from => (to, from),
        End::From => (lang, to),
        End::To => (from, lang),
    }
}

/// The two selects, side by side.
pub fn pair(from: Lang, to: Lang, cx: &ViewCx<'_>) -> View {
    let (from, to) = (copy::language(from.code()), copy::language(to.code()));
    let mut row = centred(view::row(Key::named("translate-pair")))
        .gap(cx.theme.spacing.sm)
        .child(select(
            k_pick(End::From),
            &copy::from_language(from),
            true,
            cx,
        ))
        .child(select(k_pick(End::To), &copy::to_language(to), true, cx));
    row.style.flex_wrap = taffy::FlexWrap::Wrap;
    row
}

/// The card, hung at `at`.
pub fn view(card: &Card, at: (f32, f32), width: f32, cx: &ViewCx<'_>) -> View {
    hung(k_card(), at, width, cx, |room| body(card, room, cx))
}

fn body(card: &Card, room: f32, cx: &ViewCx<'_>) -> Vec<View> {
    let size = cx.theme.type_scale;
    let text = |key, text: &str, size, weight, role| {
        view::text(Key::named(key), text, text_style(size, weight, role))
            .wrap()
            .max_width(room)
    };
    let title = |words: &str, role| {
        let key = "translate-title";
        text(key, words, size.body, Weight::Semibold, role)
    };
    let small =
        |key, words: &str, role| text(key, words, size.row_secondary, Weight::Regular, role);
    let push = |key, label, kind| button(key, label, kind, true, cx);
    let from = copy::language(card.from.code());
    let to = copy::language(card.to.code());
    match card.stage {
        Stage::Original => vec![
            title(&copy::models_ask(to), Role::TextHi),
            pair(card.from, card.to, cx),
            acts(
                vec![
                    push(k_never(), copy::TRANSLATE_NEVER, ButtonKind::Normal),
                    push(k_close(), copy::MODELS_NOT_NOW, ButtonKind::Cancel),
                    push(k_translate(), copy::TRANSLATE, ButtonKind::Main),
                ],
                cx,
            ),
        ],
        Stage::Models => vec![
            title(copy::TRANSLATE_WAITS, Role::TextHi),
            acts(
                vec![push(k_cancel(), copy::MODELS_CANCEL, ButtonKind::Cancel)],
                cx,
            ),
        ],
        Stage::Reading | Stage::Working => vec![
            title(copy::TRANSLATING, Role::TextHi),
            bar(card.done as f32 / card.all.max(1) as f32, room),
            acts(
                vec![push(k_cancel(), copy::MODELS_CANCEL, ButtonKind::Cancel)],
                cx,
            ),
        ],
        Stage::Translated => {
            let says = copy::rule_title(from, to);
            let mut line = centred(view::row(Key::named("translate-rule"))).gap(GAP);
            let words = small("translate-rule-text", &says, Role::TextHi);
            line = line.child(words.grow().min_width(0.0));
            let switch = check_capsule(k_always(), card.always, true, cx).label(says);
            vec![
                title(&copy::translated_from(from), Role::TextHi),
                line.child(switch.shrink(0.0)),
                acts(
                    vec![push(
                        k_original(),
                        copy::TRANSLATE_ORIGINAL,
                        ButtonKind::Main,
                    )],
                    cx,
                ),
            ]
        }
        Stage::Failed(fault) => {
            let why = match fault {
                Fault::Translator => copy::TRANSLATE_FAILED,
                Fault::NoText => copy::TRANSLATE_NO_TEXT,
            };
            let mut ends = vec![push(k_close(), copy::MODELS_CLOSE, ButtonKind::Cancel)];
            let mut out = vec![title(why, Role::Warning)];
            if fault == Fault::Translator {
                let stays = copy::translate_page_stays(from);
                out.push(small("translate-line", &stays, Role::TextLo));
                ends.push(push(k_translate(), copy::MODELS_RETRY, ButtonKind::Main));
            }
            out.push(acts(ends, cx));
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_app::controls::testing::{
        fit::{check_fit, FitFault, FIT_SIZES},
        texts,
    };
    use celestina_paint::Theme;

    use super::*;
    use crate::models_card::testing::{drawn, WIDTH};

    fn card(stage: Stage) -> Card {
        Card {
            from: Lang::ENGLISH,
            to: Lang::SPANISH,
            stage,
            done: 3,
            all: 12,
            always: false,
        }
    }

    fn on_window(card: &Card, theme: &Theme, size: (f32, f32)) -> View {
        drawn(theme, size, |cx| view(card, (54.0, 52.0), WIDTH, cx))
    }

    fn words(stage: Stage) -> Vec<String> {
        let mut out = Vec::new();
        let size = (1248.0, 768.0);
        texts(&on_window(&card(stage), &Theme::dark(), size), &mut out);
        out
    }

    #[test]
    fn the_offer_names_both_languages_and_its_three_answers() {
        let (en, es) = (copy::language("en"), copy::language("es"));
        assert_eq!(
            words(Stage::Original),
            [
                copy::models_ask(es),
                copy::from_language(en),
                copy::to_language(es),
                copy::TRANSLATE_NEVER.to_owned(),
                copy::MODELS_NOT_NOW.to_owned(),
                copy::TRANSLATE.to_owned(),
            ]
        );
        assert_eq!(
            words(Stage::Translated),
            [
                copy::translated_from(en),
                copy::rule_title(en, es),
                copy::TRANSLATE_ORIGINAL.to_owned(),
            ]
        );
    }

    #[test]
    fn every_state_fits_the_window() {
        for stage in [
            Stage::Original,
            Stage::Models,
            Stage::Reading,
            Stage::Working,
            Stage::Translated,
            Stage::Failed(Fault::Translator),
            Stage::Failed(Fault::NoText),
        ] {
            let card = card(stage);
            let build = |theme: &Theme, size| on_window(&card, theme, size);
            let mut faults = check_fit(&build, FIT_SIZES[0]);
            // The card stands alone here: the empty side is the page's.
            faults.retain(|at| !matches!(at, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
            assert_eq!(faults, vec![], "{stage:?}");
        }
    }

    #[test]
    fn only_languages_with_models_are_choices() {
        let pair = (Lang::ENGLISH, Lang::SPANISH);
        for end in [End::From, End::To] {
            let all = choices(end, pair);
            assert!(all.contains(&pair.0) && all.contains(&pair.1), "{end:?}");
            for lang in all {
                let (from, to) = changed(end, lang, pair);
                assert!(Route::between(from, to).is_some(), "{from} {to}");
            }
        }
    }
}
