//! Ajustes > translation: the rows of the `"Traducir siempre"` rules and of the languages never offered, and
//! the dialog that adds a rule, and the models on disk. What it costs to download is [`crate::models_card`]'s to say.

use berilo_copy as copy;
use berilo_settings_ui::info_row;
use berilo_translate::{
    catalogue, translator, Desk, Lang, Model, Route, Rule, Shown as Asked, Step,
};
use celestina_app::{
    controls::{button, icon_button, select, ButtonKind, Label},
    modal::{sized, DialogSize},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use crate::{
    kit::{centred, text_style},
    models_card::{self, acts, GAP},
    translate_card::End,
};

const SIZE: DialogSize = DialogSize::Base;

/// A rule as its row shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleRow {
    pub from: Lang,
    pub to: Lang,
    pub models: Models,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Models {
    Ready,
    /// Two of them, both on disk.
    ThroughEnglish,
    /// The next page tries the download again.
    Waiting,
    Missing,
}

impl RuleRow {
    pub fn of(rule: Rule, desk: &Desk) -> Self {
        let Rule { from, to, waiting } = rule;
        let two = Route::between(from, to).is_some_and(|r| r.models().count() > 1);
        let models = match (desk.ready(from, to), two) {
            (true, false) => Models::Ready,
            (true, true) => Models::ThroughEnglish,
            (false, _) if waiting => Models::Waiting,
            (false, _) => Models::Missing,
        };
        Self { from, to, models }
    }
}

/// What the settings page shows of translation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub always: Vec<RuleRow>,
    pub never: Vec<Lang>,
    /// The models on disk, and whether each is being deleted.
    pub kept: Vec<(&'static Model, bool)>,
    pub dialog: Option<Dialog>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// The two languages, and nothing to download nor to change.
    Form { from: Lang, to: Lang, says: Says },
    /// The models' question, download or failure.
    Models(Asked),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says {
    /// The rule can be added.
    Ready,
    /// It is there already.
    Same,
    /// Another download is under way.
    Busy,
    NoWay,
}

/// The place of `lang` among every language.
fn at(lang: Lang) -> u64 {
    Lang::all().position(|l| l == lang).unwrap_or_default() as u64
}

/// The select of a rule's target.
pub fn k_into(from: Lang) -> Key {
    Key::indexed("translate-rule-into", at(from))
}
pub fn k_remove(from: Lang) -> Key {
    Key::indexed("translate-rule-remove", at(from))
}
pub fn k_offer(lang: Lang) -> Key {
    Key::indexed("translate-never-remove", at(lang))
}
/// Deletes the model at this place of the catalogue.
pub fn k_delete(model: &Model) -> Key {
    let all = catalogue::models();
    let at = all.iter().position(|m| m == model).unwrap_or(all.len());
    Key::indexed("translate-model-delete", at as u64)
}
/// The dialog's select at this end.
pub fn k_pick(end: End) -> Key {
    Key::indexed("translate-rule-pick", end as u64)
}
pub fn k_add() -> Key {
    Key::named("translate-rule-add")
}
pub fn k_cancel() -> Key {
    Key::named("translate-rule-cancel")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Choose the target of the rule of this language.
    Into(Lang),
    Remove(Lang),
    /// Offer this language again.
    Offer(Lang),
    /// Delete this model from the disk.
    Delete(&'static Model),
    Pick(End),
    Add,
    Cancel,
}

pub fn clicked(key: Key) -> Option<Click> {
    let fixed = [
        (k_pick(End::From), Click::Pick(End::From)),
        (k_pick(End::To), Click::Pick(End::To)),
        (k_add(), Click::Add),
        (k_cancel(), Click::Cancel),
    ];
    let rows = Lang::all().flat_map(|lang| {
        [
            (k_into(lang), Click::Into(lang)),
            (k_remove(lang), Click::Remove(lang)),
            (k_offer(lang), Click::Offer(lang)),
        ]
    });
    let kept = catalogue::models();
    let kept = kept.iter().map(|m| (k_delete(m), Click::Delete(m)));
    fixed
        .into_iter()
        .chain(rows)
        .chain(kept)
        .find_map(|(k, click)| (k == key).then_some(click))
}

/// The rules' rows, for the card of their group.
pub fn always(shown: &Shown, cx: &ViewCx<'_>) -> Vec<View> {
    let row = |rule: &RuleRow| {
        let code = rule.from.code();
        let says = match rule.models {
            Models::Ready => copy::RULE_READY,
            Models::ThroughEnglish => copy::RULE_THROUGH,
            Models::Waiting => copy::RULE_WAITS,
            Models::Missing => copy::RULE_NO_MODEL,
        };
        let into = copy::rule_into(copy::language(rule.to.code()));
        let remove = Label::owned(copy::rule_remove(copy::language(code)));
        info_row(
            &format!("translate-rule-{code}"),
            Some("languages"),
            &copy::language_title(code),
            Some(says),
            Role::TextHi,
            vec![
                select(k_into(rule.from), &into, true, cx),
                icon_button(k_remove(rule.from), "x", remove, true, cx),
            ],
            cx,
        )
    };
    shown.always.iter().map(row).collect()
}

/// The rows of the languages never offered.
pub fn never(shown: &Shown, cx: &ViewCx<'_>) -> Vec<View> {
    let row = |lang: &Lang| {
        let remove = Label::new(copy::SETTINGS_TEXTS.remove);
        info_row(
            &format!("translate-never-{}", lang.code()),
            Some("globe"),
            &copy::language_title(lang.code()),
            None,
            Role::TextHi,
            vec![icon_button(k_offer(*lang), "x", remove, true, cx)],
            cx,
        )
    };
    shown.never.iter().map(row).collect()
}

/// What the models on disk take with the engine that reads them, which Berilo
/// carries; `None` without models.
pub fn kept_size(shown: &Shown) -> Option<u64> {
    let models: u64 = shown.kept.iter().map(|(model, _)| model.size()).sum();
    (models > 0).then(|| models + engine_size())
}

fn engine_size() -> u64 {
    (translator::GLUE.len() + translator::WASM.len()) as u64
}

/// The rows of the models on disk.
pub fn kept(shown: &Shown, cx: &ViewCx<'_>) -> Vec<View> {
    let row = |name: &str, icon, title: &str, note: &str, end| {
        info_row(name, Some(icon), title, Some(note), Role::TextHi, end, cx)
    };
    if shown.kept.is_empty() {
        let (title, note) = (copy::KEPT_NONE, copy::KEPT_NONE_NOTE);
        return vec![row("translate-kept-none", "info", title, note, Vec::new())];
    }
    let engine = copy::kept_size(engine_size());
    let title = copy::KEPT_ENGINE;
    let engine = row("translate-engine", "package", title, &engine, Vec::new());
    let models = shown.kept.iter().map(|(model, leaving)| {
        let (from, to) = (model.from().code(), model.to().code());
        let erase = copy::SETTINGS_TEXTS.erase;
        let erase = button(k_delete(model), erase, ButtonKind::Normal, !leaving, cx);
        row(
            &format!("translate-model-{from}-{to}"),
            "languages",
            &copy::kept_model(from, to),
            &copy::kept_size(model.size()),
            vec![erase],
        )
    });
    std::iter::once(engine).chain(models).collect()
}

/// `"De"` and `"A"`, each with its select.
fn pair(from: Lang, to: Lang, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_secondary;
    let line = |end: End, word: &str, lang: Lang| {
        let part = |name| Key::indexed(name, end as u64);
        let word = view::text(
            part("translate-rule-word"),
            word,
            text_style(size, Weight::Regular, Role::TextHi),
        );
        // Both selects start at one line.
        let word = view::row(part("translate-rule-end"))
            .width(cx.theme.spacing.lg + cx.theme.spacing.sm)
            .child(word);
        centred(view::row(part("translate-rule-line")))
            .gap(cx.theme.spacing.sm)
            .child(word)
            .child(select(
                k_pick(end),
                &copy::language_title(lang.code()),
                true,
                cx,
            ))
    };
    view::col(Key::named("translate-rule-pair"))
        .gap(GAP)
        .child(line(End::From, copy::RULE_FROM, from))
        .child(line(End::To, copy::RULE_TO, to))
}

/// The dialog, for the window's modal layer.
pub fn dialog(dialog: &Dialog, cx: &ViewCx<'_>) -> View {
    let room = (SIZE.width(cx.size.0, cx.theme) - 2.0 * cx.theme.spacing.lg).max(0.0);
    let body = match dialog {
        Dialog::Models(asked) => {
            let asks = asked.step == Step::Asks;
            let pair = asks.then(|| pair(asked.from, asked.to, cx));
            models_card::body(asked, pair, room, cx)
        }
        Dialog::Form { from, to, says } => form((*from, *to), *says, room, cx),
    };
    let body = view::col(Key::named("translate-rule-dialog"))
        .gap(GAP)
        .children(body);
    sized(SIZE, body)
}

fn form((from, to): (Lang, Lang), says: Says, room: f32, cx: &ViewCx<'_>) -> Vec<View> {
    let size = cx.theme.type_scale;
    let text = |key, text, size, weight, role| {
        view::text(Key::named(key), text, text_style(size, weight, role))
            .wrap()
            .max_width(room)
    };
    let title = text(
        "translate-rule-title",
        copy::RULES_TITLE,
        size.body,
        Weight::Semibold,
        Role::TextHi,
    );
    let note = match says {
        Says::Ready => None,
        Says::Same => Some(copy::RULE_SAME),
        Says::Busy => Some(copy::RULE_BUSY),
        Says::NoWay => Some(copy::RULE_NO_WAY),
    };
    let note = note.map(|note| {
        let key = "translate-rule-note";
        text(
            key,
            note,
            size.row_secondary,
            Weight::Regular,
            Role::Warning,
        )
    });
    let (cancel, add) = (copy::MODELS_CANCEL, copy::SETTINGS_TEXTS.add);
    let buttons = vec![
        button(k_cancel(), cancel, ButtonKind::Cancel, true, cx),
        button(k_add(), add, ButtonKind::Main, says == Says::Ready, cx),
    ];
    [title, pair(from, to, cx)]
        .into_iter()
        .chain(note)
        .chain([acts(buttons, cx)])
        .collect()
}

#[cfg(test)]
mod tests {
    use berilo_translate::{Reason, Trouble};
    use celestina_app::controls::testing::{
        fit::{self, check_fit, FitFault, FIT_SIZES},
        texts,
    };
    use celestina_paint::Theme;

    use super::*;
    use crate::models_card::testing::drawn;

    const EN: Lang = Lang::ENGLISH;
    const ES: Lang = Lang::SPANISH;

    fn asked(replaces: Option<Lang>, missing: usize, step: Step) -> Dialog {
        Dialog::Models(Asked {
            from: EN,
            to: ES,
            reason: Reason::Rule { replaces },
            missing,
            models: 1,
            bytes: 36_576_277,
            step,
        })
    }

    fn words(of: &Dialog) -> Vec<String> {
        let mut out = Vec::new();
        let size = (1248.0, 768.0);
        texts(&drawn(&Theme::dark(), size, |cx| dialog(of, cx)), &mut out);
        out
    }

    #[test]
    fn a_rule_with_its_models_is_added_and_another_target_asks() {
        let says = Says::Ready;
        let form = Dialog::Form {
            from: EN,
            to: ES,
            says,
        };
        let pair = [
            copy::RULES_TITLE.to_owned(),
            copy::RULE_FROM.to_owned(),
            copy::language_title("en"),
            copy::RULE_TO.to_owned(),
            copy::language_title("es"),
        ];
        let said = words(&form);
        assert_eq!(said.get(..5), Some(&pair[..]));
        assert!(said.iter().any(|w| w == copy::SETTINGS_TEXTS.add));
        let said = words(&asked(Lang::of("fr"), 0, Step::Asks));
        assert_eq!(said.get(..5), Some(&pair[..]));
        assert!(said.iter().any(|w| w == copy::RULE_CHANGE));
    }

    #[test]
    fn a_row_says_what_its_models_are() {
        let mut desk = Desk::default();
        let rule = |waiting| Rule {
            from: EN,
            to: ES,
            waiting,
        };
        assert_eq!(RuleRow::of(rule(true), &desk).models, Models::Waiting);
        assert_eq!(RuleRow::of(rule(false), &desk).models, Models::Missing);
        let files = Route::between(EN, ES).map(|r| r.files().collect());
        desk.found(files.unwrap_or_default());
        assert_eq!(RuleRow::of(rule(true), &desk).models, Models::Ready);
    }

    #[test]
    fn every_dialog_fits() {
        let mut every = vec![
            asked(None, 2, Step::Asks),
            asked(Lang::of("fr"), 1, Step::Asks),
            asked(None, 1, Step::Downloading(20_000_000)),
            asked(None, 1, Step::Failed(Trouble::Offline)),
            asked(None, 1, Step::Failed(Trouble::Wrong)),
        ];
        let says = [Says::Ready, Says::Same, Says::Busy, Says::NoWay];
        let (from, to) = (EN, ES);
        every.extend(says.map(|says| Dialog::Form { from, to, says }));
        for of in every {
            let build = |theme: &Theme, size| {
                drawn(theme, size, |cx| fit::dialog(dialog(&of, cx), size, theme))
            };
            let mut faults = check_fit(&build, FIT_SIZES[0]);
            // A dialog stands alone in its layer.
            faults.retain(|at| !matches!(at, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
            assert_eq!(faults, vec![], "{of:?}");
        }
    }

    #[test]
    fn a_click_names_its_language() {
        assert_eq!(clicked(k_remove(ES)), Some(Click::Remove(ES)));
        assert_eq!(clicked(k_offer(EN)), Some(Click::Offer(EN)));
        assert_eq!(clicked(k_into(EN)), Some(Click::Into(EN)));
        for model in catalogue::models() {
            assert_eq!(clicked(k_delete(model)), Some(Click::Delete(model)));
        }
        assert_eq!(clicked(Key::named("window")), None);
    }
}
