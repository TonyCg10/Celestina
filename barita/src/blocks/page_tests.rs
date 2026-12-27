//! The page «Bloqueos» and its editor «Nueva regla», over the preview's rules with the fake's clock.
// language-contract: product-copy

use std::{sync::Arc, time::Instant};

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaState, AreaView, CallError, FakeSource, Link,
    NetDetail, NetRequest, RuleDest, Source, NEEDS_NEWER,
};
use celestina_app::{
    controls::{
        segment_key,
        testing::{laid_out, rect_of, texts},
    },
    App, ControlSurface, SurfaceLook, TickCx, UiEvent, View,
};
use celestina_paint::{Role, Theme};
use celestina_ui::{Key, Tree, ViewKind};

use super::{
    dialog, editor,
    page::{self, RulesPage},
    Ask,
};
use crate::{
    app::{Barita, Section},
    args::{Args, Open},
    clock::Zone,
    connections,
    copy::{self, blocks as words},
    source::{Env, Workers, TEST_NOW},
};

const WIDE: (f32, f32) = (960.0, 640.0);
const MINIMUM: (f32, f32) = (640.0, 420.0);
const FLOORP: &str = "flatpak:one.ablaze.floorp";
const CLAUDE: &str = "desktop:com.anthropic.Claude";
const REVERTED: &str = "reverted:0123456789abcdef0123456789abcdef";

fn env_of(source: Arc<dyn Source>) -> Env {
    Env {
        source,
        workers: Workers::new(),
        zone: Zone::utc(),
    }
}

fn setup() -> (Env, Arc<FakeSource>) {
    let fake = Arc::new(FakeSource::preview());
    fake.set_now(TEST_NOW);
    (env_of(Arc::clone(&fake) as Arc<dyn Source>), fake)
}

/// A source whose `net_rules` area says only why it cannot be read.
struct Stopped(AreaState, Option<&'static str>);

impl Source for Stopped {
    fn link(&self) -> Link {
        Link::Ready
    }

    fn actions(&self) -> Vec<ActionKind> {
        Vec::new()
    }

    fn area(&self, _area: Area) -> AreaView {
        AreaView {
            state: self.0.clone(),
            reason: self.1.map(str::to_owned),
            ..AreaView::default()
        }
    }

    fn act(&self, _: &[Action], _: bool) -> Result<ActionResult, CallError> {
        Err(CallError::ReadOnly)
    }

    fn undo(&self, _: &str) -> Result<ActionResult, CallError> {
        Err(CallError::ReadOnly)
    }
}

fn build(size: (f32, f32), make: impl FnOnce(&celestina_app::ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), make)
}

fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

fn has(found: &[String], text: &str) -> bool {
    found.iter().any(|shown| shown == text)
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn enabled(view: &View, key: Key) -> Option<bool> {
    find(view, key).map(|node| node.interactive)
}

/// The page at `size`, laid out too, so a layout that cannot be solved fails here.
fn shown(page: &RulesPage, env: &Env, busy: bool, size: (f32, f32)) -> View {
    let _ = laid_out(build(size, |cx| page.view(env, busy, cx)), size);
    build(size, |cx| page.view(env, busy, cx))
}

/// The whole window on Bloqueos, board included.
fn window(env: &Env, size: (f32, f32)) -> Vec<String> {
    let mut app = Barita::new(env.clone());
    app.select(Section::Blocks);
    let view = build(size, |cx| app.view(cx));
    let found = texts_of(&view);
    let _ = laid_out(view, size);
    found
}

fn click(page: &mut RulesPage, env: &Env, key: Key) -> page::Handled {
    page.handle(&UiEvent::Click(key), env, false, None)
}

fn typed(page: &mut RulesPage, env: &Env, field: celestina_app::FieldId, text: &str) {
    let handled = page.handle(&UiEvent::FieldChanged(field), env, false, Some(text));
    assert!(handled.taken);
}

#[test]
fn the_page_lists_the_rules_by_application_and_what_was_undone() {
    let (env, _) = setup();
    for size in [WIDE, MINIMUM] {
        let found = window(&env, size);
        for text in [
            "2 reglas · 6 intentos rechazados hoy",
            "ads.example.net",
            words::SUBDOMAINS,
            words::WHOLE_NETWORK,
            "4 intentos hoy",
            words::NEW_RULE,
            words::SEE_CONNECTIONS,
            "Floorp · 192.0.2.0/24",
            words::REVERTED_TIMEOUT,
            words::HINT,
        ] {
            assert!(has(&found, text), "{size:?}: no {text:?} in {found:#?}");
        }
        for lead in [
            "Por nombre · 1 dirección ahora · desde ",
            "Fuera de este equipo · desde ",
        ] {
            assert!(
                found.iter().any(|t| t.starts_with(lead)),
                "{lead}: {found:#?}"
            );
        }
    }
}

#[test]
fn the_search_filters_by_application_or_destination() {
    let (env, _) = setup();
    let mut page = RulesPage::new();
    typed(&mut page, &env, page::SEARCH, "claude");
    let found = texts_of(&shown(&page, &env, false, WIDE));
    assert!(has(&found, words::WHOLE_NETWORK));
    assert!(!has(&found, "ads.example.net"));
    typed(&mut page, &env, page::SEARCH, "ADS.example");
    assert!(has(
        &texts_of(&shown(&page, &env, false, WIDE)),
        "ads.example.net"
    ));
    typed(&mut page, &env, page::SEARCH, "zzz");
    assert!(has(
        &texts_of(&shown(&page, &env, false, WIDE)),
        words::NO_MATCH
    ));
}

#[test]
fn without_rules_the_page_says_so() {
    let (env, fake) = setup();
    for id in ["n1", "n2"] {
        assert!(fake.net(&NetRequest::Remove { id: id.to_owned() }).is_ok());
    }
    let found = window(&env, MINIMUM);
    assert!(has(&found, words::EMPTY_TITLE), "{found:#?}");
    assert!(has(&found, words::EMPTY_TEXT));
    assert!(has(&found, "0 reglas · 0 intentos rechazados hoy"));
}

#[test]
fn the_cross_removes_the_rule_and_see_connections_names_the_application() {
    let (env, _) = setup();
    let mut page = RulesPage::new();
    assert_eq!(
        click(&mut page, &env, page::remove_key("n1")).ask,
        Some(Ask::Remove {
            id: "n1".to_owned()
        })
    );
    assert_eq!(
        click(&mut page, &env, page::see_key(CLAUDE)).open_app,
        Some(CLAUDE.to_owned())
    );
}

#[test]
fn applying_again_sends_the_undone_block_unless_a_window_runs() {
    let (env, _) = setup();
    let mut page = RulesPage::new();
    let view = shown(&page, &env, true, WIDE);
    assert_eq!(enabled(&view, page::again_key(REVERTED)), Some(false));
    assert!(page
        .handle(&UiEvent::Click(page::again_key(REVERTED)), &env, true, None)
        .ask
        .is_none());

    let view = shown(&page, &env, false, WIDE);
    assert_eq!(enabled(&view, page::again_key(REVERTED)), Some(true));
    assert_eq!(
        click(&mut page, &env, page::again_key(REVERTED)).ask,
        Some(Ask::Block {
            app: FLOORP.to_owned(),
            dest: Some(RuleDest::Addr {
                addr: "192.0.2.0/24".to_owned()
            }),
        })
    );
}

#[test]
fn what_is_never_blocked_folds() {
    let (env, _) = setup();
    let mut page = RulesPage::new();
    assert!(!has(
        &texts_of(&shown(&page, &env, false, WIDE)),
        words::NEVER_SERVICES
    ));
    assert!(click(&mut page, &env, page::never_key()).taken);
    let found = texts_of(&shown(&page, &env, false, MINIMUM));
    assert!(has(&found, words::NEVER_SERVICES));
    assert!(has(&found, words::NEVER_ANY_SUB));
}

#[test]
fn each_way_calistod_cannot_block_has_its_board_and_its_commands() {
    let env = |state, reason| env_of(Arc::new(Stopped(state, reason)));
    let unavailable = AreaState::Unavailable;
    let down = env(unavailable.clone(), Some("calistod is not running"));
    let nocap = env(unavailable.clone(), Some("no CAP_NET_ADMIN"));
    let off = env(AreaState::Disabled, None);
    let old = env(unavailable.clone(), Some(NEEDS_NEWER));
    for size in [WIDE, MINIMUM] {
        for (env, title, command) in [
            (&down, words::DOWN_TITLE, Some(words::DOWN_COMMAND)),
            (&nocap, words::NOCAP_TITLE, Some(words::NOCAP_COMMANDS[0])),
            (
                &off,
                words::SWITCH_TITLE,
                Some(crate::copy::connections::OFF_COMMAND),
            ),
            (&old, words::OLD_CALISTO, None),
        ] {
            let found = window(env, size);
            assert!(has(&found, title), "{title}: {found:#?}");
            assert!(
                command.is_none_or(|command| has(&found, command)),
                "{title}"
            );
            assert!(!has(&found, words::NEW_RULE), "{title}");
        }
    }
    // A reason that does not mean «nothing is blocked» does not claim it.
    let refused = env(unavailable, Some("calistod refused this session"));
    let found = window(&refused, WIDE);
    assert!(!has(&found, words::DOWN_TITLE));
    assert!(has(
        &found,
        &copy::states::unreadable(Section::Blocks.title())
    ));

    let mut page = RulesPage::new();
    let copied = |handled: page::Handled| handled.copy.map(|(text, _)| text);
    assert_eq!(
        copied(click(&mut page, &down, page::copy_down_key())),
        Some(words::DOWN_COMMAND.to_owned())
    );
    assert_eq!(
        copied(click(&mut page, &nocap, page::copy_nocap_key())),
        Some(words::NOCAP_COMMANDS.join("\n"))
    );
}

#[test]
fn paused_rules_are_listed_without_counts_and_can_be_resumed() {
    let (env, fake) = setup();
    fake.set_net_detail(Some(NetDetail::Paused));
    let mut page = RulesPage::new();
    let view = shown(&page, &env, false, WIDE);
    let found = texts_of(&view);
    for text in [words::PAUSED_TITLE, words::IN_PAUSE, "ads.example.net"] {
        assert!(has(&found, text), "{text}: {found:#?}");
    }
    assert_eq!(enabled(&view, page::new_key()), Some(false));
    assert_eq!(page::status(&env), words::PAUSED);
    assert_eq!(
        click(&mut page, &env, page::resume_key()).ask,
        Some(Ask::Resume)
    );

    fake.set_net_detail(Some(NetDetail::BadFile));
    let found = texts_of(&shown(&page, &env, false, MINIMUM));
    assert!(has(&found, words::BAD_FILE_TITLE));
    assert!(!has(&found, words::RESUME));
}

/// The editor's card as the dialog lays it out.
fn editor_view(page: &RulesPage, env: &Env, size: (f32, f32)) -> View {
    let view = build(size, |cx| {
        page.modal(env, false, cx)
            .unwrap_or_else(|| unreachable!("the editor is open"))
    });
    let _ = laid_out(view, size);
    build(size, |cx| {
        page.modal(env, false, cx)
            .unwrap_or_else(|| unreachable!("the editor is open"))
    })
}

fn open_editor(env: &Env) -> RulesPage {
    let mut page = RulesPage::new();
    let handled = click(&mut page, env, page::new_key());
    assert_eq!(handled.focus, Some(dialog::cancel_key()));
    page
}

/// The application the editor picks, by its name in the drop-down.
fn pick(page: &mut RulesPage, env: &Env, name: &str) {
    let menu = click(page, env, editor::app_key()).menu;
    let (anchor, items) = menu.unwrap_or_else(|| unreachable!("the drop-down has items"));
    let at = items.iter().position(|item| item.label == name);
    let at = at.unwrap_or_else(|| unreachable!("{name} can be blocked"));
    assert!(page.menu_picked(anchor, at));
}

#[test]
fn the_editor_offers_only_what_can_be_blocked_and_asks_for_a_name_or_an_address() {
    let (env, _) = setup();
    let mut page = open_editor(&env);
    let (_, items) = click(&mut page, &env, editor::app_key())
        .menu
        .unwrap_or_else(|| unreachable!("the drop-down has items"));
    let names: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert!(names.contains(&"Floorp"), "{names:?}");
    for never in ["opencode", "Network Manager"] {
        assert!(!names.contains(&never), "{names:?}");
    }
    pick(&mut page, &env, "Floorp");

    let view = editor_view(&page, &env, WIDE);
    let found = texts_of(&view);
    for text in [
        words::NEW_RULE,
        words::APPLICATION,
        words::WHAT,
        words::NAME_OR_ADDRESS,
        words::WITH_SUBDOMAINS,
        words::SUBDOMAINS_NOTE,
    ] {
        assert!(has(&found, text), "{text}: {found:#?}");
    }
    assert_eq!(enabled(&view, dialog::ok_key()), Some(false));
    typed(&mut page, &env, editor::NAME, "   ");
    assert!(click(&mut page, &env, dialog::ok_key()).ask.is_none());

    typed(&mut page, &env, editor::NAME, " example.com ");
    assert!(click(&mut page, &env, editor::subdomains_key()).taken);
    let view = editor_view(&page, &env, WIDE);
    assert!(has(&texts_of(&view), "(*.example.com)"));
    assert_eq!(enabled(&view, dialog::ok_key()), Some(true));
    assert_eq!(
        click(&mut page, &env, dialog::ok_key()).ask,
        Some(Ask::Block {
            app: FLOORP.to_owned(),
            dest: Some(RuleDest::Name {
                name: "example.com".to_owned(),
                subdomains: true,
            }),
        })
    );
    assert!(editor_closed(&page, &env));
}

fn editor_closed(page: &RulesPage, env: &Env) -> bool {
    let mut closed = false;
    build(WIDE, |cx| {
        closed = page.modal(env, false, cx).is_none();
        celestina_ui::view::col(Key::named("none"))
    });
    closed
}

#[test]
fn the_editor_takes_an_address_or_the_whole_network() {
    let (env, _) = setup();
    let mut page = open_editor(&env);
    pick(&mut page, &env, "Floorp");
    typed(&mut page, &env, editor::NAME, "198.51.100.0/24");
    assert_eq!(
        click(&mut page, &env, dialog::ok_key()).ask,
        Some(Ask::Block {
            app: FLOORP.to_owned(),
            dest: Some(RuleDest::Addr {
                addr: "198.51.100.0/24".to_owned()
            }),
        })
    );

    let mut page = open_editor(&env);
    pick(&mut page, &env, "Floorp");
    assert!(click(&mut page, &env, segment_key(&editor::kind_key(), 0)).taken);
    assert!(!has(
        &texts_of(&editor_view(&page, &env, WIDE)),
        words::NAME_OR_ADDRESS
    ));
    assert_eq!(
        click(&mut page, &env, dialog::ok_key()).ask,
        Some(Ask::Block {
            app: FLOORP.to_owned(),
            dest: None,
        })
    );
}

#[test]
fn cancel_closes_the_editor_and_gives_the_focus_back() {
    let (env, _) = setup();
    let mut page = open_editor(&env);
    let handled = click(&mut page, &env, dialog::cancel_key());
    assert_eq!(handled.focus, Some(page::new_key()));
    assert!(handled.ask.is_none());
    assert!(editor_closed(&page, &env));
}

#[test]
fn the_editor_fits_the_smallest_window() {
    let (env, _) = setup();
    let mut page = open_editor(&env);
    typed(&mut page, &env, editor::NAME, "example.com");
    let tree = laid_out(editor_view(&page, &env, MINIMUM), MINIMUM);
    let body = rect_of(&tree, Key::indexed("barita-rule-dialog", 0));
    // The host's card pads the content above and below.
    let card = body.h + 2.0 * Theme::dark().spacing.lg;
    assert!(card <= MINIMUM.1, "{body:?}");
}

#[test]
fn resumen_and_the_command_line_lead_to_bloqueos() {
    let (env, _) = setup();
    let mut app = Barita::new(env.clone());
    let view = build(WIDE, |cx| app.view(cx));
    let found = texts_of(&view);
    assert!(
        has(&found, "2 reglas · 6 intentos rechazados hoy"),
        "{found:#?}"
    );
    let row = crate::widgets::row_key("barita-summary", Section::Blocks.index() as u64);
    assert!(app.handle(&UiEvent::Click(row)));
    assert_eq!(app.section(), Section::Blocks);
    assert_eq!(app.badge(Section::Blocks), 0);

    app.select(Section::Connections);
    assert!(app.handle(&UiEvent::Click(connections::see_blocks_key())));
    assert_eq!(app.section(), Section::Blocks);

    for word in ["bloqueos", "blocks"] {
        let target = Args::parse(["--page", word]).map(|args| args.target());
        assert_eq!(target, Ok(Some(Open::Page(Section::Blocks))));
    }
    assert_eq!(Section::Blocks.shortcut_id(), Some(8));
    assert!(app.shortcut_selects(9));
    assert_eq!(app.section(), Section::Antivirus);
}

/// One tick of the page over its own layout at `size`, as the host runs it before a frame.
fn tick(page: &mut RulesPage, env: &Env, size: (f32, f32)) {
    let mut tree = laid_out(build(size, |cx| page.view(env, false, cx)), size);
    let view = build(size, |cx| page.view(env, false, cx));
    page.tick(&mut TickCx::new(
        Instant::now(),
        true,
        &mut tree,
        Some(&view),
    ));
}

/// What the window loses of its least height for the page to scroll the first rule away.
const SHORTER: f32 = 24.0;

/// Whether the row of rule `id` is wholly inside the page's viewport.
fn in_view(page: &RulesPage, env: &Env, id: &str, size: (f32, f32)) -> bool {
    let tree = laid_out(build(size, |cx| page.view(env, false, cx)), size);
    let area = rect_of(&tree, page::page_key());
    let row = rect_of(&tree, page::row_key(id));
    row.y >= area.y - 0.5 && row.y + row.h <= area.y + area.h + 0.5
}

fn lit(page: &RulesPage, env: &Env, id: &str) -> bool {
    let view = shown(page, env, false, MINIMUM);
    find(&view, page::row_key(id)).is_some_and(|row| {
        row.children.iter().any(|child| {
            matches!(
                child.kind,
                ViewKind::Box {
                    fill: Some(Role::SelectedWash),
                    ..
                }
            )
        })
    })
}

#[test]
fn a_shown_rule_is_scrolled_into_view_and_lit_until_its_time_is_up() {
    let (env, _) = setup();
    // Short enough that the first rule scrolls out of the page.
    let short = (MINIMUM.0, MINIMUM.1 - SHORTER);
    let mut page = RulesPage::new();
    tick(&mut page, &env, short);
    let scroll = UiEvent::Scroll(page::page_key(), 0.0, 10_000.0);
    assert!(page.handle(&scroll, &env, false, None).taken);
    tick(&mut page, &env, short);
    tick(&mut page, &env, short);
    assert!(!in_view(&page, &env, "n1", short));

    let Some(first) = page.light("n1", &env) else {
        unreachable!("n1 is in the preview");
    };
    assert!(!first.search_cleared);
    tick(&mut page, &env, short);
    tick(&mut page, &env, short);
    assert!(in_view(&page, &env, "n1", short));
    assert!(lit(&page, &env, "n1"));

    let Some(second) = page.light("n1", &env) else {
        unreachable!("n1 is in the preview");
    };
    page.unlight(first.turn);
    assert!(lit(&page, &env, "n1"), "an old timer ends nothing");
    page.unlight(second.turn);
    assert!(!lit(&page, &env, "n1"));
}

#[test]
fn a_search_that_hides_the_shown_rule_is_cleared() {
    let (env, _) = setup();
    let mut page = RulesPage::new();
    typed(&mut page, &env, page::SEARCH, "claude");
    assert_eq!(
        page.light("n2", &env).map(|l| l.search_cleared),
        Some(false)
    );
    assert_eq!(page.light("n1", &env).map(|l| l.search_cleared), Some(true));
    assert!(lit(&page, &env, "n1"));
    assert_eq!(page.light("n99", &env), None);
    assert!(!lit(&page, &env, "n1"));
}

#[test]
fn a_group_button_keeps_the_label_gap_above_its_card() {
    let (env, _) = setup();
    let page = RulesPage::new();
    let size = WIDE;
    let tree = laid_out(build(size, |cx| page.view(&env, false, cx)), size);
    let gap = celestina_tokens::generated::control::SECTION_LABEL_GAP_BELOW;
    for app in [FLOORP, CLAUDE] {
        let button = rect_of(&tree, page::see_key(app));
        let card = rect_of(
            &tree,
            Key::indexed("barita-rules-card", crate::widgets::id_of(app)),
        );
        let space = card.y - (button.y + button.h);
        assert!(space >= gap - 0.5, "{app}: {space} px under the button");
    }
}
