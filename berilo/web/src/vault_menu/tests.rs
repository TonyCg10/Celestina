//! The menu's keys, masked fields and layout at the window's sizes.

use std::time::Instant;

use celestina_app::{
    controls::testing::{
        fit::{check_fit, FitFault},
        laid_out, rect_of, texts,
    },
    controls::ImageHandle,
    ControlSurface, Key, SurfaceLook, ViewCx,
};
use celestina_paint::Theme;
use celestina_ui::{view, FieldId, Tree, View};

use berilo_engine::FetchId;
use berilo_vault_io::{
    items::{Field, GenSpec, ItemKind},
    menu::{
        icons::Icons, Ask, CustomShown, DetailShown, FieldShown, FormFieldShown, FormShown,
        GenMode, GenShown, ListShown, MenuClick, MenuShown, Page, RowShown, Screen, Slot,
        TrashShown,
    },
};

use super::*;

/// The window's smallest size.
const SMALLEST: (f32, f32) = (640.0, 420.0);
const LONG: &str = "A name so long that it cannot possibly fit in one row of the vault menu at all";

fn shown(screen: Screen, page: Page) -> MenuShown {
    MenuShown {
        screen,
        page,
        site: "bank.example".into(),
        busy: false,
        offline: true,
        managed: true,
        writable: true,
        notice: Some("copied"),
        ask: None,
    }
}

fn row(id: &str, fillable: bool) -> RowShown {
    RowShown {
        id: id.into(),
        kind: ItemKind::Login,
        name: LONG.into(),
        user: Some(LONG.into()),
        fillable,
        deleted: None,
        icon: None,
    }
}

fn spec() -> GenSpec {
    GenSpec {
        len: 20,
        symbols: true,
        digits_only: false,
        nonconfusable: false,
        words: false,
    }
}

fn input(field: Field, value: &str) -> FormFieldShown {
    FormFieldShown {
        field: FormField::Field(field),
        value: value.into(),
        masked: is_secret(field),
    }
}

fn made(mode: GenMode, output: &str) -> GenShown {
    let words = matches!(mode, GenMode::Phrase | GenMode::UserWords);
    let len = if words { 5 } else { 20 };
    GenShown {
        mode,
        spec: GenSpec {
            len,
            words,
            ..spec()
        },
        output: Some(output.into()),
        hidden: false,
        mail: "ana@example.org".into(),
        number: true,
        capital: false,
    }
}

/// The generator in `mode`, its page changed by `change`.
fn generator(mode: GenMode, change: impl FnOnce(&mut GenShown)) -> MenuShown {
    let mut gen = made(mode, "cobrelince42");
    change(&mut gen);
    shown(Screen::Generator, Page::Generator(gen))
}

fn form(kind: ItemKind) -> Page {
    Page::Form(FormShown {
        id: None,
        kind,
        fields: vec![
            input(Field::Name, LONG),
            input(Field::Username, "ana@example.org"),
            input(Field::Password, "s3cr3t-Kv9"),
            input(Field::Notes, "one\ntwo"),
        ],
        uris: vec!["https://bank.example".into()],
        custom: vec![CustomShown {
            name: "PIN".into(),
            value: FormFieldShown {
                field: FormField::CustomValue(0),
                value: "4821".into(),
                masked: true,
            },
            hidden: true,
        }],
        folder: "Home".into(),
        folders: vec!["Home".into()],
        favorite: false,
        dirty: true,
        loading: false,
        saving: false,
        error: Some(("not saved", LONG)),
        unconfirmed: false,
        can_take_from_page: true,
    })
}

fn detail() -> Page {
    let field = |field, value: Option<&str>, secret| FieldShown {
        slot: Slot::Field(field),
        name: None,
        value: value.map(Into::into),
        secret,
    };
    Page::Detail(DetailShown {
        id: "a".into(),
        kind: ItemKind::Login,
        name: LONG.into(),
        folder: Some("Home".into()),
        favorite: true,
        uris: vec!["https://bank.example/a/very/long/path/that/does/not/fit".into()],
        fields: vec![
            field(Field::Username, Some("ana@example.org"), false),
            field(Field::Password, None, true),
            field(Field::Totp, Some("482913"), true),
            field(Field::Notes, None, true),
        ],
        history: vec![FieldShown {
            slot: Slot::History(0),
            name: None,
            value: None,
            secret: true,
        }],
        edited: "2026-12-03T10:00:00Z".into(),
        fillable: true,
        code_fill: true,
        refusal: None,
        confirm: Some(LONG.into()),
        editable: true,
        totp_left: Some(18),
    })
}

fn screens() -> Vec<MenuShown> {
    let list = |all: Vec<RowShown>| {
        Page::List(ListShown {
            search: "".into(),
            kind: None,
            folder: None,
            folders: vec!["Home".into()],
            suggestions: vec![row("s", true)],
            favorites: vec![row("f", false)],
            all,
            refusal: Some(LONG.into()),
            confirm: Some(LONG.into()),
        })
    };
    let many = (0..30).map(|i| row(&i.to_string(), false)).collect();
    vec![
        shown(Screen::Off, Page::Off(LONG)),
        shown(Screen::Locked, Page::Locked),
        shown(Screen::List, list(many)),
        shown(Screen::List, list(Vec::new())),
        shown(Screen::Detail, detail()),
        shown(Screen::Form, form(ItemKind::Login)),
        shown(Screen::Form, form(ItemKind::Card)),
        shown(
            Screen::Generator,
            Page::Generator(made(
                GenMode::Password,
                "Kv9#tR2m!xQ7pLd4Kv9#tR2m!xQ7pLd4Kv9#tR2m!xQ7pLd4",
            )),
        ),
        shown(
            Screen::Trash,
            Page::Trash(TrashShown {
                search: "".into(),
                rows: vec![row("t", false)],
            }),
        ),
        generator(GenMode::Phrase, |_| {}),
        generator(GenMode::UserWords, |_| {}),
        generator(GenMode::UserPlus, |gen| gen.mail = "".into()),
    ]
}

fn state(menu: MenuShown) -> State {
    let mut state = State::default();
    state.set(Some(menu));
    state
}

fn menu_view(state: &State, theme: &Theme, size: (f32, f32)) -> View {
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let tree = Tree::new(false, theme);
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        let menu = state.view(Key::named("panel"), (16.0, 100.0), cx);
        view::col(Key::named("window"))
            .size(size.0, size.1)
            .children(menu)
    })
}

#[test]
fn icons_are_asked_for_rows_on_screen_and_drawn_in_them() {
    let mut menu = screens().swap_remove(2);
    if let Page::List(list) = &mut menu.page {
        list.refusal = None;
        list.confirm = None;
        let rows = list
            .suggestions
            .iter_mut()
            .chain(&mut list.favorites)
            .chain(&mut list.all);
        for (i, row) in rows.enumerate() {
            row.icon = Some(format!("s{i}.example.com"));
        }
    }
    let mut state = state(menu);
    let theme = Theme::dark().windowed();
    let size = (1280.0, 600.0);
    let tree = laid_out(menu_view(&state, &theme, size), size);
    let hosts = state.on_screen(|key| tree.node_by_key(key).map(|id| tree.rect(id)));
    assert!(!hosts.is_empty() && hosts.len() < 12, "{hosts:?}");
    assert_eq!(hosts[0], "s0.example.com");

    let mut icons = Icons::default();
    assert!(icons.ask(&hosts[0]));
    icons.sent(&hosts[0], FetchId(1));
    assert!(icons.arrived(FetchId(1), Some((vec![0; 4], (1, 1)))));
    let handle = ImageHandle {
        id: celestina_paint::PixmapId(7),
        size: (1, 1),
    };
    assert!(state.upload(&icons, |_, _| Some(handle)).is_empty());
    let view = menu_view(&state, &theme, size);
    let drawn = laid_out(view, size);
    assert!(drawn.node_by_key(Key::named("vm-row-site")).is_some());
    state.set(None);
    assert_eq!(state.upload(&icons, |_, _| Some(handle)), vec![handle]);
}

#[test]
fn keys_map_back_to_clicks() {
    let list = state(screens().swap_remove(2));
    assert_eq!(list.click_of(k_vault_key()), Some(VaultClick::Toggle));
    let open = list.click_of(Key::indexed("vm-open", 1));
    assert_eq!(open, Some(VaultClick::Menu(MenuClick::Open("f".into()))));
    let fill = list.click_of(Key::indexed("vm-fill", 0));
    assert_eq!(fill, Some(VaultClick::Menu(MenuClick::Fill("s".into()))));
    let mut plain = screens().swap_remove(2);
    if let Page::List(rows) = &mut plain.page {
        rows.confirm = None;
    }
    let choose = state(plain).click_of(Pick::Kind.anchor());
    assert_eq!(choose, Some(VaultClick::Choose(Pick::Kind)));
    assert_eq!(list.click_of(Key::named("other")), None);
    let detail = state(screens().swap_remove(4));
    let code = detail.click_of(Key::named("vm-fill-code"));
    assert_eq!(
        code,
        Some(VaultClick::Menu(MenuClick::FillCode("a".into())))
    );
    let reveal = detail.click_of(Key::indexed("vm-reveal", 1));
    assert_eq!(
        reveal,
        Some(VaultClick::Menu(MenuClick::Reveal(Slot::Field(
            Field::Password
        ))))
    );
}

#[test]
fn a_question_takes_the_clicks_and_opens_on_its_button() {
    let mut asked = screens().swap_remove(5);
    asked.ask = Some(Ask::Save("Bank".into()));
    let asking = state(asked);
    let save = asking.modal_focus();
    assert!(save.is_some());
    let click = save.and_then(|key| asking.click_of(key));
    assert_eq!(click, Some(VaultClick::Menu(MenuClick::Save)));
    assert_eq!(asking.click_of(Key::named("vm-back")), None);
    let mut trash = screens().swap_remove(4);
    trash.ask = Some(Ask::Trash("Bank".into()));
    let trash = state(trash);
    let focus = trash.modal_focus().and_then(|key| trash.click_of(key));
    assert_eq!(focus, Some(VaultClick::Menu(MenuClick::KeepEditing)));
}

#[test]
fn a_masked_field_draws_no_text_and_still_reads_back() {
    let state = state(screens().swap_remove(5));
    let theme = Theme::dark().windowed();
    let view = menu_view(&state, &theme, (1280.0, 600.0));
    let mut drawn = Vec::new();
    texts(&view, &mut drawn);
    assert!(!drawn.iter().any(|t| t.contains("s3cr3t") || t == "4821"));
    assert!(!format!("{view:?}").contains("s3cr3t"));
    let password = input_key(FormField::Field(Field::Password));
    assert_eq!(
        state.secret_typed(password),
        Some(MenuClick::Input(
            FormField::Field(Field::Password),
            "s3cr3t-Kv9".into()
        ))
    );
}

#[test]
fn masked_notes_draw_dots_and_ask_to_be_shown() {
    let notes = FormField::Field(Field::Notes);
    let mut menu = screens().swap_remove(5);
    if let Page::Form(form) = &mut menu.page {
        for field in form.fields.iter_mut().filter(|f| f.field == notes) {
            field.masked = true;
        }
    }
    let state = state(menu);
    let theme = Theme::dark().windowed();
    let size = (1280.0, 600.0);
    let tree = laid_out(menu_view(&state, &theme, size), size);
    assert!(tree.editor(NOTES).is_none());
    assert!(tree.node_by_key(Key::named("vm-notes-mask")).is_some());
    let eye = Key::indexed("vm-eye", field_id(notes).0);
    assert_eq!(
        state.click_of(eye),
        Some(VaultClick::Menu(MenuClick::RevealField(notes)))
    );
}

#[test]
fn a_creation_nobody_confirmed_offers_no_retry() {
    let retries = |unconfirmed| {
        let mut menu = screens().swap_remove(5);
        // The offline line has a retry of its own.
        menu.offline = false;
        if let Page::Form(form) = &mut menu.page {
            form.unconfirmed = unconfirmed;
        }
        let theme = Theme::dark().windowed();
        let view = menu_view(&state(menu), &theme, (1280.0, 600.0));
        let mut drawn = Vec::new();
        texts(&view, &mut drawn);
        drawn.iter().any(|t| t == copy::VAULT_RETRY)
    };
    assert!(retries(false));
    assert!(!retries(true));
}

#[test]
fn the_slider_counts_from_the_modes_shortest() {
    let password = state(generator(GenMode::Password, |_| {}));
    let slider = Key::named("vm-length");
    assert_eq!(password.slid(slider, 4), Some(MenuClick::GenLength(12)));
    let phrase = state(generator(GenMode::Phrase, |_| {}));
    assert_eq!(phrase.slid(slider, 4), Some(MenuClick::GenLength(7)));
    assert_eq!(phrase.slid(Key::named("other"), 4), None);
    let user = state(generator(GenMode::UserWords, |_| {}));
    assert_eq!(user.slid(slider, 4), None);
}

/// The clicks the screen on show offers for the generator's switches.
fn switches(menu: MenuShown) -> Vec<GenOption> {
    let state = state(menu);
    let bound = state.shown().map(|shown| bindings(&state, shown));
    bound
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(_, click)| match click {
            VaultClick::Menu(MenuClick::Gen(option)) => Some(option),
            _ => None,
        })
        .collect()
}

#[test]
fn a_switch_that_would_be_ignored_is_disabled() {
    use GenOption::{DigitsOnly, Nonconfusable, Symbols, UserCapital, UserNumber};
    let password = |digits, confusable| {
        switches(generator(GenMode::Password, |gen| {
            gen.spec.digits_only = digits;
            gen.spec.nonconfusable = confusable;
        }))
    };
    assert_eq!(password(false, false), [Symbols, DigitsOnly, Nonconfusable]);
    assert_eq!(password(true, false), [DigitsOnly]);
    assert_eq!(password(false, true), [DigitsOnly, Nonconfusable]);
    assert_eq!(switches(generator(GenMode::Phrase, |_| {})), []);
    let words = switches(generator(GenMode::UserWords, |_| {}));
    assert_eq!(words, [UserNumber, UserCapital]);
    assert_eq!(switches(generator(GenMode::UserPlus, |_| {})), []);
}

#[test]
fn a_tag_without_an_address_asks_for_one() {
    let words = |mail: &str, output: Option<&str>| {
        let menu = generator(GenMode::UserPlus, |gen| {
            gen.mail = mail.into();
            gen.output = output.map(Into::into);
        });
        let theme = Theme::dark().windowed();
        let view = menu_view(&state(menu), &theme, WIDE);
        let mut drawn = Vec::new();
        texts(&view, &mut drawn);
        drawn.iter().any(|t| t == copy::VAULT_GEN_MAIL_BAD)
    };
    assert!(words("ana", None));
    assert!(words("", None));
    assert!(!words("ana@example.org", Some("ana+k7mw2q@example.org")));
    assert!(!words("ana@example.org", None));
}

#[test]
fn the_mail_field_is_typed_into_the_model() {
    let state = state(generator(GenMode::UserPlus, |_| {}));
    let typed = state.typed(MAIL, "a@example.org");
    assert_eq!(typed, Some(MenuClick::GenMail("a@example.org".into())));
    assert_eq!(state.typed(FieldId(1), "x"), None);
}

#[test]
fn every_screen_lays_out_without_overflow() {
    let size = (1280.0, 600.0);
    let theme = Theme::dark().windowed();
    for menu in screens() {
        let screen = menu.screen;
        let state = state(menu);
        let tree = laid_out(menu_view(&state, &theme, size), size);
        let card = rect_of(&tree, Key::named("panel"));
        assert!(card.x >= 0.0 && card.y + card.h <= size.1, "{screen:?}");
        assert!((card.w - WIDTH).abs() < 0.5, "{screen:?}");
        for key in ["vm-head", "vm-actions", "vm-tabs"] {
            if tree.node_by_key(Key::named(key)).is_some() {
                let part = rect_of(&tree, Key::named(key));
                assert!(
                    part.y + part.h <= card.y + card.h + 0.5 && part.x + part.w <= card.x + card.w,
                    "{screen:?} {key}: {part:?} past {card:?}"
                );
            }
        }
        let build = |theme: &Theme, size| menu_view(&state, theme, size);
        let mut faults = check_fit(&build, SMALLEST);
        // A menu hangs at one side of the window by design.
        faults.retain(|f| {
            !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. }))
        });
        assert_eq!(faults, vec![], "{screen:?}");
    }
}

/// The window the scroll tests draw in.
const WIDE: (f32, f32) = (1280.0, 600.0);

/// Lays the menu out, hands the scroll what a tick would and turns the wheel
/// over `key`: whether the menu took it, and the offset it settled at.
fn wheeled(state: &mut State, key: Key, dy: f32) -> (bool, f32) {
    let theme = Theme::dark().windowed();
    let tree = laid_out(menu_view(state, &theme, WIDE), WIDE);
    let screen = state.shown().map(|s| s.screen).unwrap_or(Screen::Off);
    let content = rect_of(&tree, parts::k_content(screen)).h;
    let view = rect_of(&tree, parts::k_body()).h;
    state.scroll.set_extent(content, view);
    let took = state.wheel(key, dy);
    state
        .scroll
        .tick(Instant::now() + std::time::Duration::from_secs(1), true);
    (took, state.scroll.offset())
}

/// A list of 61 rows with nothing but rows in it.
fn long_list() -> MenuShown {
    let mut menu = screens().swap_remove(2);
    menu.offline = false;
    menu.notice = None;
    if let Page::List(list) = &mut menu.page {
        list.refusal = None;
        list.confirm = None;
        list.suggestions = vec![row("s", true)];
        list.favorites = vec![row("f", false)];
        list.all = (0..59).map(|i| row(&i.to_string(), false)).collect();
    }
    menu
}

#[test]
fn the_wheel_scrolls_the_menu() {
    let mut menu = state(long_list());
    let row = Key::indexed("vm-row", 3);
    let (took, offset) = wheeled(&mut menu, row, 120.0);
    assert!(took && offset > 0.0, "{offset}");
    for _ in 0..200 {
        menu.wheel(row, 400.0);
    }
    let (_, end) = wheeled(&mut menu, row, 400.0);
    let (_, again) = wheeled(&mut menu, row, 400.0);
    assert!((end - again).abs() < 0.5, "{end} {again}");
    // A button, the catcher of a gap and the area under the rows.
    for key in [
        Key::indexed("vm-copy", 2),
        Key::named("vm-catcher"),
        celestina_app::wheel_key(parts::k_scroll()),
    ] {
        assert!(menu.wheel(key, -10.0), "{key:?}");
    }
}

#[test]
fn the_wheel_of_another_card_is_not_the_menus() {
    let mut menu = state(long_list());
    let (took, offset) = wheeled(&mut menu, Key::named("focus-list-catcher"), 120.0);
    assert!(!took && offset == 0.0);
    menu.set(None);
    assert!(!menu.wheel(Key::named("vm-catcher"), 120.0));
}

#[test]
fn each_page_scrolls() {
    let screens = screens();
    for at in [4, 5, 7, 8] {
        let mut menu = shown(screens[at].screen, Page::Locked);
        menu.page = self::screens().swap_remove(at).page;
        if let Page::Trash(trash) = &mut menu.page {
            trash.rows = (0..20).map(|i| row(&i.to_string(), false)).collect();
        }
        let screen = menu.screen;
        let mut state = state(menu);
        // As short as the card gets.
        state.body = Some(80.0);
        let (took, offset) = wheeled(&mut state, Key::named("vm-catcher"), 120.0);
        assert!(took && offset > 0.0, "{screen:?} {offset}");
    }
}

#[test]
fn back_returns_to_the_same_row() {
    let mut menu = state(long_list());
    let (_, left) = wheeled(&mut menu, Key::indexed("vm-row", 3), 120.0);
    assert!(left > 0.0);
    menu.set(Some(screens().swap_remove(4)));
    assert_eq!(menu.scroll.offset(), 0.0);
    menu.set(Some(screens().swap_remove(5)));
    assert_eq!(menu.scroll.offset(), 0.0);
    menu.set(Some(long_list()));
    assert_eq!(menu.scroll.offset(), left);
    menu.set(Some(screens().swap_remove(1)));
    menu.set(Some(long_list()));
    assert_eq!(menu.scroll.offset(), 0.0);
}

#[test]
fn every_binding_has_a_view() {
    let mut all = screens();
    all.push(long_list());
    let mut empty = long_list();
    if let Page::List(list) = &mut empty.page {
        list.suggestions.clear();
        list.favorites.clear();
        list.all.clear();
    }
    all.push(empty);
    let mut unasked = screens().swap_remove(4);
    if let Page::Detail(detail) = &mut unasked.page {
        detail.confirm = None;
    }
    all.push(unasked);
    let theme = Theme::dark().windowed();
    for menu in all {
        let screen = menu.screen;
        let state = state(menu);
        let tree = laid_out(menu_view(&state, &theme, WIDE), WIDE);
        let bound = state.shown().map(|shown| bindings(&state, shown));
        for (key, click) in bound.unwrap_or_default() {
            assert!(tree.node_by_key(key).is_some(), "{screen:?}: {click:?}");
        }
    }
}

/// The node keyed `key` in `view`.
fn node(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| node(child, key))
}

/// The look values of a node: its corner, its insets, its gap and its text.
fn look(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    match &view.kind {
        celestina_ui::ViewKind::Box { radius, .. } if *radius > 0.0 => {
            out.push(format!("radius {radius}"));
        }
        celestina_ui::ViewKind::Text { style, .. } => out.push(format!("size {}", style.size)),
        _ => {}
    }
    let zero = taffy::LengthPercentage::length(0.0);
    if view.style.padding.left != zero {
        out.push(format!("padding {:?}", view.style.padding.left));
    }
    if view.style.gap.width != zero {
        out.push(format!("gap {:?}", view.style.gap.width));
    }
    out
}

#[test]
fn the_menu_follows_the_theme() {
    let plain = Theme::dark().windowed();
    let mut other = plain.clone();
    other.radius_lg += 5.0;
    other.radius_md += 3.0;
    other.radius_button += 3.0;
    for space in [
        &mut other.spacing.xs,
        &mut other.spacing.sm,
        &mut other.spacing.md,
        &mut other.spacing.lg,
    ] {
        *space += 1.5;
    }
    other.metrics.plate_padding += 5.0;
    for size in [
        &mut other.type_scale.mini,
        &mut other.type_scale.caption,
        &mut other.type_scale.row_secondary,
        &mut other.type_scale.body,
        &mut other.type_scale.row_title,
    ] {
        *size *= 1.25;
    }
    let state = state(long_list());
    let (a, b) = (
        menu_view(&state, &plain, WIDE),
        menu_view(&state, &other, WIDE),
    );
    for key in [
        Key::named("panel"),
        Key::named("vm-head"),
        Key::named("vm-title"),
        Key::named("vm-all-card"),
        Key::indexed("vm-row", 1),
        Key::named("vm-row-name"),
        Key::named("vm-row-sub"),
        parts::k_tabs(),
        parts::k_content(Screen::List),
    ] {
        let (Some(a), Some(b)) = (node(&a, key), node(&b, key)) else {
            unreachable!("no node {key:?}");
        };
        let (a, b) = (look(a), look(b));
        assert!(!a.is_empty(), "{key:?}");
        assert!(
            a.iter().all(|value| !b.contains(value)),
            "{key:?} {a:?} {b:?}"
        );
    }
}

#[test]
fn the_menu_keeps_no_look_constant() {
    let sources = [
        include_str!("mod.rs"),
        include_str!("parts.rs"),
        include_str!("list.rs"),
        include_str!("detail.rs"),
        include_str!("form.rs"),
        include_str!("generator.rs"),
        include_str!("trash.rs"),
        include_str!("sync.rs"),
    ];
    // The card's size is layout, not look.
    let layout = ["WIDTH", "MAX_HEIGHT"];
    for source in sources {
        for line in source.lines() {
            let Some((_, rest)) = line.split_once("const ") else {
                continue;
            };
            let Some((name, kind)) = rest.split_once(':') else {
                continue;
            };
            let number = kind.trim_start().starts_with("f32");
            assert!(!number || layout.contains(&name), "{line}");
        }
    }
}
