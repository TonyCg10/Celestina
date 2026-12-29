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
        GenShown, ListShown, MenuClick, MenuShown, Page, RowShown, Screen, Slot, TrashShown,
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
        spec: spec(),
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
            Page::Generator(GenShown {
                spec: spec(),
                output: Some("Kv9#tR2m!xQ7pLd4Kv9#tR2m!xQ7pLd4Kv9#tR2m!xQ7pLd4".into()),
                hidden: false,
            }),
        ),
        shown(
            Screen::Trash,
            Page::Trash(TrashShown {
                search: "".into(),
                rows: vec![row("t", false)],
            }),
        ),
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
    let choose = list.click_of(Pick::Kind.anchor());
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
fn a_length_is_taken_only_in_range() {
    let state = state(screens().swap_remove(7));
    assert_eq!(state.typed(LENGTH, "2"), None);
    assert_eq!(state.typed(LENGTH, "24"), Some(MenuClick::GenLength(24)));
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
